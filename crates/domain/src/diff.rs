//! Compare confirmed installations without inferring removal from a missing observation.
use crate::asset::{Asset, Installation, Manager};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Clone)]
pub struct Snapshot {
    pub assets: Vec<Asset>,
    pub homebrew_checked: bool,
    pub homebrew_gaps: Vec<String>,
    pub checked_environments: BTreeSet<String>,
    pub manual_absences: BTreeSet<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    Added(Asset),
    Removed(Asset),
    Updated { before: Asset, after: Asset },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Uncertain {
    Ambiguous(Vec<String>),
    NotChecked(String),
    UnknownVersion(String),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Diff {
    pub changes: Vec<Change>,
    pub uncertain: Vec<Uncertain>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Homebrew(String, String, String),
    Manual(String),
    Global(Manager, String, String),
}

impl Key {
    fn of(asset: &Asset) -> Self {
        match &asset.installation {
            Installation::Homebrew { prefix, formula } => {
                Self::Homebrew(prefix.clone(), formula.clone(), asset.name.clone())
            }
            Installation::Manual => Self::Manual(asset.path.clone()),
            Installation::Global {
                manager,
                environment,
            } => Self::Global(*manager, environment.clone(), asset.name.clone()),
        }
    }

    fn absence_confirmable(&self, snapshot: &Snapshot) -> bool {
        match self {
            Self::Global(_, env, _) => snapshot.checked_environments.contains(env),
            Self::Manual(path) => snapshot.manual_absences.contains(path),
            Self::Homebrew(prefix, formula, product) => {
                let cellar = format!("{prefix}/Cellar");
                let rack = format!("{cellar}/{}", formula.rsplit('/').next().unwrap_or(formula));
                snapshot.homebrew_checked
                    && !snapshot.homebrew_gaps.iter().any(|p| {
                        if p == prefix || p == &cellar || p == &rack {
                            return true;
                        }
                        let Some(rest) = p.strip_prefix(&rack).and_then(|s| s.strip_prefix('/'))
                        else {
                            return false;
                        };
                        // A broken npm manifest does not invalidate the enclosing Node receipt.
                        !rest.contains('/') || product == "npm"
                    })
            }
        }
    }
}

/// Compare one collection scope. Multiple kegs at one prefix have no unique upgrade path.
pub fn compare(mut before: Snapshot, mut after: Snapshot) -> Diff {
    let mut groups = BTreeMap::<Key, (Vec<Asset>, Vec<Asset>)>::new();
    for asset in before.assets.drain(..) {
        groups.entry(Key::of(&asset)).or_default().0.push(asset);
    }
    for asset in after.assets.drain(..) {
        groups.entry(Key::of(&asset)).or_default().1.push(asset);
    }
    let mut result = Diff::default();
    for (key, (mut old, mut new)) in groups {
        if old.len() > 1 || new.len() > 1 {
            let paths = old
                .into_iter()
                .chain(new)
                .map(|a| a.path)
                .collect::<BTreeSet<_>>();
            result
                .uncertain
                .push(Uncertain::Ambiguous(paths.into_iter().collect()));
            continue;
        }
        match (old.pop(), new.pop()) {
            (Some(a), Some(b)) => {
                if a.version.is_none() || b.version.is_none() {
                    result.uncertain.push(Uncertain::UnknownVersion(b.path));
                } else if a.version != b.version || a.path != b.path {
                    if matches!(key, Key::Homebrew(..))
                        && (!key.absence_confirmable(&before) || !key.absence_confirmable(&after))
                    {
                        // An unreadable keg may still contain either of these versions.
                        result
                            .uncertain
                            .push(Uncertain::Ambiguous(vec![a.path, b.path]));
                        continue;
                    }
                    result.changes.push(Change::Updated {
                        before: a,
                        after: b,
                    });
                }
            }
            (None, Some(a)) if key.absence_confirmable(&before) => {
                result.changes.push(Change::Added(a))
            }
            (Some(a), None) if key.absence_confirmable(&after) => {
                result.changes.push(Change::Removed(a))
            }
            (Some(a), None) | (None, Some(a)) => {
                result.uncertain.push(Uncertain::NotChecked(a.path))
            }
            (None, None) => unreachable!("each key was observed at least once"),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brew(prefix: &str, version: &str) -> Asset {
        Asset {
            name: "composer".into(),
            version: Some(version.into()),
            installation: Installation::Homebrew {
                prefix: prefix.into(),
                formula: "composer".into(),
            },
            path: format!("{prefix}/Cellar/composer/{version}/bin/composer"),
            preferred: false,
            aliases: vec![],
            evidence: "receipt".into(),
        }
    }

    fn manual() -> Asset {
        Asset {
            installation: Installation::Manual,
            path: "/tools/composer".into(),
            evidence: "PHAR".into(),
            ..brew("/brew", "1")
        }
    }

    fn scanned(assets: Vec<Asset>) -> Snapshot {
        Snapshot {
            assets,
            homebrew_checked: true,
            ..Default::default()
        }
    }

    #[test]
    fn upgrade_moves_the_keg_but_does_not_change_the_manual_copy() {
        let mut alias = manual();
        alias.aliases.push("/alias".into());
        alias.preferred = true;
        let diff = compare(
            scanned(vec![brew("/brew", "1"), manual()]),
            scanned(vec![alias, brew("/brew", "2")]),
        );
        assert_eq!(
            diff.changes,
            [Change::Updated {
                before: brew("/brew", "1"),
                after: brew("/brew", "2")
            }]
        );
        assert!(diff.uncertain.is_empty());
        assert_eq!(
            compare(scanned(vec![manual()]), scanned(vec![manual()])),
            Diff::default()
        );
    }

    #[test]
    fn missing_manual_copy_requires_an_explicit_check_of_its_real_path() {
        let empty = || Snapshot {
            manual_absences: [manual().path].into(),
            ..Default::default()
        };
        assert_eq!(
            compare(scanned(vec![manual()]), empty()).changes,
            [Change::Removed(manual())]
        );
        assert_eq!(
            compare(empty(), scanned(vec![manual()])).changes,
            [Change::Added(manual())]
        );
        let unknown = compare(scanned(vec![manual()]), scanned(vec![]));
        assert!(unknown.changes.is_empty());
        assert_eq!(unknown.uncertain, [Uncertain::NotChecked(manual().path)]);
    }

    #[test]
    fn a_failed_prefix_does_not_hide_an_unrelated_change() {
        let mut after = scanned(vec![brew("/brew2", "1")]);
        after.homebrew_gaps.push("/brew/Cellar/composer".into());
        let diff = compare(scanned(vec![brew("/brew", "1")]), after);
        assert_eq!(diff.changes, [Change::Added(brew("/brew2", "1"))]);
        assert_eq!(
            diff.uncertain,
            [Uncertain::NotChecked(brew("/brew", "1").path)]
        );
    }

    #[test]
    fn an_unreadable_old_keg_prevents_claiming_an_upgrade() {
        let mut after = scanned(vec![brew("/brew", "2")]);
        after.homebrew_gaps.push("/brew/Cellar/composer/1".into());
        let diff = compare(scanned(vec![brew("/brew", "1")]), after);
        assert!(diff.changes.is_empty());
        assert!(matches!(&diff.uncertain[..], [Uncertain::Ambiguous(_)]));
    }

    #[test]
    fn bundled_npm_and_node_are_separate_even_in_one_keg() {
        let node = |v: &str| Asset {
            name: "Node.js".into(),
            installation: Installation::Homebrew {
                prefix: "/brew".into(),
                formula: "node@22".into(),
            },
            path: format!("/brew/Cellar/node@22/{v}"),
            ..brew("/brew", v)
        };
        let npm = Asset {
            name: "npm".into(),
            path: "/brew/Cellar/node@22/1/lib/node_modules/npm".into(),
            ..node("1")
        };
        let mut after = scanned(vec![node("2")]);
        after.homebrew_gaps = vec![
            "/brew/Cellar/php/1".into(),
            "/brew/Cellar/node@22/2/lib/node_modules/npm/package.json".into(),
        ];
        let diff = compare(scanned(vec![node("1"), npm.clone()]), after);
        assert_eq!(
            diff.changes,
            [Change::Updated {
                before: node("1"),
                after: node("2")
            }]
        );
        assert_eq!(diff.uncertain, [Uncertain::NotChecked(npm.path)]);
    }

    #[test]
    fn global_packages_require_complete_coverage_for_removal() {
        let global = Asset {
            installation: Installation::Global {
                manager: Manager::Composer,
                environment: "/a".into(),
            },
            ..manual()
        };
        let unknown = compare(scanned(vec![global.clone()]), scanned(vec![]));
        assert!(unknown.changes.is_empty());
        assert_eq!(
            unknown.uncertain,
            [Uncertain::NotChecked(global.path.clone())]
        );
        let mut empty = scanned(vec![]);
        empty.checked_environments.insert("/a".into());
        assert_eq!(
            compare(scanned(vec![global.clone()]), empty).changes,
            [Change::Removed(global)]
        );
    }

    #[test]
    fn unknown_versions_and_multiple_kegs_are_inconclusive() {
        let before = scanned(vec![brew("/brew", "1"), brew("/brew", "2"), manual()]);
        let after = scanned(vec![
            brew("/brew", "3"),
            Asset {
                version: None,
                ..manual()
            },
        ]);
        let diff = compare(before, after);
        assert!(diff.changes.is_empty());
        assert!(
            matches!(&diff.uncertain[..],[Uncertain::Ambiguous(paths),Uncertain::UnknownVersion(_)] if paths.len()==3)
        );
    }
}
