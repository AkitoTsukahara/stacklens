//! Correlate evidence without transferring state across copies, repositories or revisions.
use crate::{
    assessment::Impact,
    collection::Manager,
    github::data::{Data, HistoryStore, Source},
    history::DeviceHistory,
    packages::{Index, Target},
    report::{CopyCheck, Snapshot},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub struct Evidence {
    pub scope: String,
    pub position: String,
    pub revision: Option<String>,
    pub version: Option<String>,
    pub source: String,
    pub status: String,
    pub observed: i64,
    pub synced: Option<i64>,
    pub inactive: bool,
    pub failed: bool,
    pub stale: bool,
    pub fixed: Option<String>,
    pub severity: Option<crate::packages::Severity>,
    pub alert: Option<i64>,
}
#[derive(Default)]
pub struct Group {
    pub ids: BTreeSet<String>,
    pub evidence: Vec<Evidence>,
}
#[derive(Default)]
pub struct Product {
    pub groups: Vec<Group>,
    pub other: Vec<Evidence>,
}
/// Findings for one repository. A local match and an open Dependabot
/// alert may refer to the same advisory. Never merge across repositories.
#[derive(Default)]
pub struct RepositoryReview {
    pub products: BTreeMap<(String, String), Product>,
    pub checked: usize,
    pub unsupported: usize,
    pub unverified: usize,
    pub stale: bool,
    pub feed_failed: bool,
}

impl RepositoryReview {
    fn add(&mut self, eco: &str, name: &str, ids: Vec<String>, row: &Evidence) {
        self.products
            .entry((ecosystem(eco), name.to_owned()))
            .or_default()
            .add(ids, row.clone());
    }
}

#[derive(Default)]
pub struct Report {
    pub reviews: BTreeMap<i64, RepositoryReview>,
    pub products: BTreeMap<(String, String), Product>,
    pub github_unreadable: bool,
}
pub struct Catalogs<'a> {
    pub packagist: &'a Snapshot<Index>,
    pub npm: &'a Snapshot<Index>,
}
impl Catalogs<'_> {
    pub fn feed(&self, manager: Manager) -> &Snapshot<Index> {
        match manager {
            Manager::Composer => self.packagist,
            Manager::Npm => self.npm,
        }
    }
}

fn ecosystem(value: &str) -> String {
    match value {
        "composer" | "packagist" => "Packagist".into(),
        _ => value.into(),
    }
}
impl Product {
    // Merge all overlapping sets, including a bridge between previously distinct aliases.
    fn add(&mut self, ids: impl IntoIterator<Item = String>, row: Evidence) {
        let mut group = Group {
            ids: ids.into_iter().collect(),
            evidence: vec![row],
        };
        if group.ids.is_empty() {
            self.other.extend(group.evidence);
            return;
        }
        let mut i = 0;
        while i < self.groups.len() {
            if self.groups[i].ids.is_disjoint(&group.ids) {
                i += 1;
                continue;
            }
            let mut previous = self.groups.remove(i);
            group.ids.append(&mut previous.ids);
            group.evidence.append(&mut previous.evidence);
        }
        self.groups.push(group)
    }
}
fn ids(id: &str, aliases: &[String]) -> Vec<String> {
    std::iter::once(id.to_owned())
        .chain(aliases.iter().cloned())
        .collect()
}
impl Report {
    fn product(&mut self, eco: &str, name: &str) -> &mut Product {
        self.products
            .entry((ecosystem(eco), name.to_owned()))
            .or_default()
    }
    pub fn package(&mut self, p: &Target, feeds: &Catalogs<'_>, failed: bool) {
        self.assess_package(p, feeds, failed, None)
    }
    fn assess_package(
        &mut self,
        p: &Target,
        feeds: &Catalogs<'_>,
        failed: bool,
        mut review: Option<&mut RepositoryReview>,
    ) {
        let feed = feeds.feed(p.manager);
        let check = p.check(feed);
        if let Some(r) = review.as_deref_mut() {
            if check.reason.is_some() {
                r.unverified += 1;
            } else {
                r.checked += 1;
            }
            r.stale |= feed.stale;
            r.feed_failed |= feed.error.is_some();
        }
        let mut row = Evidence {
            scope: p.scope.clone(),
            position: p.position.clone(),
            revision: p.revision.clone(),
            version: p.version.clone(),
            source: format!(
                "OSV · {} · generation {}",
                feed.id,
                feed.generation.unwrap_or_default()
            ),
            observed: p.observed,
            synced: feed.synced_at,
            inactive: p.inactive,
            failed: failed || feed.error.is_some(),
            stale: feed.stale,
            status: "Affected range".into(),
            ..Default::default()
        };
        let product = self.product(feed.id, &p.name);
        if check.hits.is_empty() {
            row.status = if check.reason.is_none() {
                "No matches in saved ranges"
            } else {
                "Unverified"
            }
            .into();
            product.other.push(row);
        } else {
            for notice in check.hits {
                let aliases = ids(&notice.id, &notice.aliases);
                if let Some(r) = review.as_deref_mut() {
                    row.fixed = p.fixed_version(notice);
                    row.severity = Some(notice.severity);
                    r.add(feed.id, &p.name, aliases.clone(), &row);
                }
                product.add(aliases, row.clone())
            }
        }
    }
    pub fn copies(
        &mut self,
        device: Option<&DeviceHistory>,
        checks: &[CopyCheck<'_>],
        source: &Snapshot<Vec<crate::assessment::Advisory>>,
    ) {
        let Some(h) = device else { return };
        let Some(composer) = &h.composer else { return };
        let product = self.product("composer", "composer/composer");
        for (asset, c) in composer.assets.iter().zip(checks) {
            let row = Evidence {
                scope: "Composer executable".into(),
                position: c.path.into(),
                version: asset.version.clone(),
                revision: None,
                observed: h.os.latest.unix_seconds,
                synced: source.synced_at,
                source: format!("Composer · GitHub · scan {}", c.scan_id),
                failed: source.error.is_some(),
                stale: source.stale,
                inactive: false,
                status: String::new(),
                ..Default::default()
            };
            if c.assessment.findings.is_empty() {
                product.other.push(Evidence {
                    status: if c.assessment.status == crate::assessment::Status::Clear {
                        "No matches in saved ranges"
                    } else {
                        "Unverified"
                    }
                    .into(),
                    ..row
                });
                continue;
            }
            for f in &c.assessment.findings {
                let status = match f.impact {
                    Impact::Affected => "Affected range",
                    Impact::Unverified => "Check distribution patch",
                    Impact::Backported => "Backport confirmed",
                };
                product.add(
                    ids(&f.advisory.id, &f.advisory.aliases),
                    Evidence {
                        status: status.into(),
                        ..row.clone()
                    },
                );
            }
        }
    }
    pub fn github(&mut self, store: &impl HistoryStore, feeds: &Catalogs<'_>) {
        let Ok(repos) = store.repositories() else {
            self.github_unreadable = true;
            return;
        };
        for repo in repos {
            let mut review = RepositoryReview::default();
            for source in [Source::Alerts, Source::Sbom] {
                let Ok(history) = store.history(repo.id, source) else {
                    self.github_unreadable = true;
                    continue;
                };
                let Some((observed, data)) = history.last else {
                    continue;
                };
                let failed = history.failure.is_some();
                let scope = format!("GitHub · {}", repo.slug.name());
                match data {
                    Data::Issues(_) => continue,
                    Data::Alerts(alerts) => {
                        for a in alerts {
                            let row = Evidence {
                                alert: Some(a.number),
                                fixed: a.first_patched,
                                scope: scope.clone(),
                                position: a.manifest,
                                source: format!("Dependabot #{}", a.number),
                                observed,
                                status: a.state,
                                inactive: !repo.active,
                                failed,
                                ..Default::default()
                            };
                            if row.status == "open" {
                                review.add(&a.ecosystem, &a.name, a.ids.clone(), &row);
                            }
                            self.product(&a.ecosystem, &a.name).add(a.ids, row);
                        }
                    }
                    Data::Sbom(packages) => {
                        for p in packages {
                            let manager = match p.ecosystem.as_str() {
                                "composer" | "packagist" => Manager::Composer,
                                "npm" => Manager::Npm,
                                _ => {
                                    review.unsupported += 1;
                                    continue;
                                }
                            };
                            self.assess_package(
                                &Target {
                                    scan: None,
                                    project: None,
                                    manager,
                                    name: p.name,
                                    version: p.version,
                                    scope: scope.clone(),
                                    position: format!("SPDX · {}", p.key),
                                    revision: None,
                                    observed,
                                    inactive: !repo.active,
                                },
                                feeds,
                                failed,
                                Some(&mut review),
                            )
                        }
                    }
                }
            }
            if repo.active {
                self.reviews.insert(repo.id, review);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aliases_bridge_sources_but_keep_all_revisions_and_products() {
        let mut r = Report::default();
        for (eco, ids, rev) in [
            ("npm", vec!["GHSA-a"], "a"),
            ("npm", vec!["CVE-1"], "b"),
            ("npm", vec!["GHSA-a", "CVE-1"], "c"),
            ("gem", vec!["CVE-1"], "a"),
            ("npm", vec!["GHSA-b"], "a"),
        ] {
            r.product(eco, "sample").add(
                ids.into_iter().map(str::to_owned),
                Evidence {
                    revision: Some(rev.into()),
                    ..Default::default()
                },
            )
        }
        assert_eq!(r.products.len(), 2);
        let product = r.product("npm", "sample");
        assert_eq!(product.groups.len(), 2);
        assert_eq!(
            product.groups[0]
                .evidence
                .iter()
                .map(|e| e.revision.as_deref().unwrap())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from(["a", "b", "c"])
        );
    }
}
