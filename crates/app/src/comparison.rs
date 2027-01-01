//! Compare only saved observations. Never rescan a path to fill in a historical gap.
use crate::collection::{Collection, Gap, composer_inventory};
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

fn snapshot(scan: i64, collections: Vec<Collection>, gaps: &mut Vec<ScanGap>) -> Snapshot {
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

/// Default to the last two scans. IDs define chronology even when clocks move backwards.
pub fn compare_composer(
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
            let old = snapshot(before, log.collections(before)?, &mut gaps);
            let new = snapshot(after, log.collections(after)?, &mut gaps);
            Selection::Compared {
                before,
                after,
                diff: compare(old, new),
                gaps,
            }
        }
        Some(_) => Selection::Invalid,
    };
    Ok(Comparison { scans, result })
}
