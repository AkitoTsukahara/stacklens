//! Compare only saved observations. Never rescan a path to fill in a historical gap.
use crate::collection::{ADDITIONAL_SOURCES, Collection, Gap, composer_inventory};
use crate::history::{HistoryError, ScanLog, ScanTime};
pub use stacklens_domain::diff::{Change, Uncertain};
use stacklens_domain::diff::{Diff, Snapshot, compare};

#[derive(Debug)]
pub struct Comparison {
    pub scans: Vec<ScanTime>,
    pub result: Selection,
}

#[derive(Debug)]
pub enum Selection {
    FirstScan,
    Invalid,
    Compared {
        before: i64,
        after: i64,
        diff: Diff,
        gaps: Vec<ScanGap>,
    },
}

#[derive(Debug)]
pub struct ScanGap {
    pub scan: i64,
    pub source: &'static str,
    /// None indicates a missing collector, including an OS-only snapshot.
    pub gap: Option<Gap>,
}

pub(crate) fn snapshot(
    scan: i64,
    collections: Vec<Collection>,
    gaps: &mut Vec<ScanGap>,
) -> Snapshot {
    let mut snapshot = Snapshot::default();
    for source in ["homebrew/composer", "manual/composer"] {
        let Some(collection) = collections.iter().find(|c| c.source == source) else {
            gaps.push(ScanGap {
                scan,
                source,
                gap: None,
            });
            continue;
        };
        let data = &collection.observations;
        if source == "homebrew/composer" {
            snapshot.homebrew_checked = true;
            snapshot.homebrew_gaps = data.gaps.iter().map(|g| g.path.clone()).collect();
        } else {
            snapshot.manual_absences.clone_from(&data.absent);
        }
        gaps.extend(data.gaps.iter().cloned().map(|gap| ScanGap {
            scan,
            source,
            gap: Some(gap),
        }));
    }
    if let Some(inventory) = composer_inventory(collections) {
        snapshot.assets = inventory.assets;
    }
    snapshot
}

fn group_snapshot(
    scan: i64,
    source: &'static str,
    data: Option<Collection>,
    gaps: &mut Vec<ScanGap>,
) -> Snapshot {
    let Some(collection) = data else {
        gaps.push(ScanGap {
            scan,
            source,
            gap: None,
        });
        return Snapshot::default();
    };
    let data = collection.observations;
    let snapshot = Snapshot {
        checked_environments: data.checked_environments,
        homebrew_checked: source == crate::collection::FORMULAE,
        homebrew_gaps: data.gaps.iter().map(|g| g.path.clone()).collect(),
        assets: data.assets,
        ..Default::default()
    };
    gaps.extend(data.gaps.into_iter().map(|gap| ScanGap {
        scan,
        source,
        gap: Some(gap),
    }));
    snapshot
}

fn take_group(collections: &mut Vec<Collection>, source: &str) -> Option<Collection> {
    let index = collections.iter().position(|c| c.source == source)?;
    Some(collections.remove(index))
}

/// Default to the last two scans. IDs define chronology even when clocks move backwards.
pub fn compare_inventory(
    log: &impl ScanLog,
    latest: i64,
    selected: Option<(i64, i64)>,
) -> Result<Comparison, HistoryError> {
    let scans = log.scans_through(latest)?;
    let pair = selected.or_else(|| Some((scans.get(1)?.id, scans.first()?.id)));
    let result = match pair {
        None => Selection::FirstScan,
        Some((before, after))
            if before < after
                && scans.iter().any(|s| s.id == before)
                && scans.iter().any(|s| s.id == after) =>
        {
            let mut gaps = Vec::new();
            let mut old = log.collections(before)?;
            let mut new = log.collections(after)?;
            let mut diff = Diff::default();
            for &source in ADDITIONAL_SOURCES {
                let a = take_group(&mut old, source);
                let b = take_group(&mut new, source);
                if a.is_none() && b.is_none() {
                    continue;
                }
                let group = compare(
                    group_snapshot(before, source, a, &mut gaps),
                    group_snapshot(after, source, b, &mut gaps),
                );
                diff.changes.extend(group.changes);
                diff.uncertain.extend(group.uncertain);
            }
            let composer = compare(
                snapshot(before, old, &mut gaps),
                snapshot(after, new, &mut gaps),
            );
            diff.changes.extend(composer.changes);
            diff.uncertain.extend(composer.uncertain);
            Selection::Compared {
                before,
                after,
                diff,
                gaps,
            }
        }
        Some(_) => Selection::Invalid,
    };
    Ok(Comparison { scans, result })
}
