//! Replay only scan/edition pairs that actually coexisted, in commit order.
use crate::{
    assessment::{Advisory, Catalog, Interval, Version, assess},
    collection::Collection,
    comparison::snapshot,
    history::HistoryError,
    report::Snapshot,
};
use stacklens_domain::diff::{Change, Snapshot as Inventory, compare};
pub use stacklens_domain::verification::Verdict;
use stacklens_domain::verification::verify;
use std::sync::Arc;

pub struct Frame {
    pub scan: i64,
    pub generation: i64,
    pub collections: Vec<Collection>,
    pub advisories: Arc<Vec<Advisory>>,
}

pub trait Checkpoints {
    fn previous(&self, scan: i64, generation: Option<i64>) -> Result<Vec<Frame>, HistoryError>;
    fn composer_collections(&self, scan: i64) -> Result<Vec<Collection>, HistoryError>;
}

pub struct Observation {
    pub scan: i64,
    pub generation: Option<i64>,
    pub path: String,
    pub version: Option<Version>,
    pub verdict: Verdict,
    pub fixed: Option<Version>,
}

pub struct Case {
    pub advisory: String,
    pub observations: Vec<Observation>,
    matched: Version,
    range: Interval,
}

impl Case {
    fn last(&self) -> &Observation {
        self.observations
            .last()
            .expect("case starts with a finding")
    }
}

#[derive(Default)]
struct Timeline {
    previous: Option<(i64, Inventory)>,
    cases: Vec<Case>,
}

impl Timeline {
    fn observe(
        &mut self,
        scan: i64,
        generation: Option<i64>,
        inventory: Inventory,
        catalog: Option<&[Advisory]>,
    ) {
        let diff = self
            .previous
            .take()
            .filter(|(id, _)| *id != scan)
            .map(|(_, old)| compare(old, inventory.clone()))
            .unwrap_or_default();
        for case in &mut self.cases {
            let last = case.last();
            let updated = diff.changes.iter().find_map(|c| match c {
                Change::Updated { before, after } if before.path == last.path => Some(after),
                _ => None,
            });
            let asset = updated.or_else(|| inventory.assets.iter().find(|a| a.path == last.path));
            let path = asset.map_or_else(|| last.path.clone(), |a| a.path.clone());
            let version = asset
                .and_then(|a| a.version.as_deref())
                .and_then(Version::parse);
            let advisory = catalog.and_then(|data| data.iter().find(|a| a.id == case.advisory));
            let verdict = if catalog.is_none() || asset.is_none() {
                Verdict::Unverified
            } else {
                verify(
                    case.matched,
                    &case.range,
                    version,
                    advisory,
                    updated.is_some(),
                    last.verdict,
                )
            };
            if let (Some(v), Some(a)) = (version, advisory)
                && let Some(range) = a.ranges.iter().find(|r| r.contains(v))
            {
                case.matched = v;
                case.range = range.clone();
            }
            case.observations.push(Observation {
                scan,
                generation,
                path,
                version,
                verdict,
                fixed: case.range.fixed,
            });
        }
        if let Some(data) = catalog {
            for asset in &inventory.assets {
                let Some(version) = asset.version.as_deref().and_then(Version::parse) else {
                    continue;
                };
                for finding in assess(asset, Catalog::Available(data), &[]).findings {
                    let id = &finding.advisory.id;
                    if self
                        .cases
                        .iter()
                        .any(|c| c.advisory == *id && c.last().path == asset.path)
                    {
                        continue;
                    }
                    let first = Observation {
                        scan,
                        generation,
                        path: asset.path.clone(),
                        version: Some(version),
                        verdict: Verdict::Match,
                        fixed: finding.range.fixed,
                    };
                    self.cases.push(Case {
                        advisory: id.clone(),
                        matched: version,
                        range: finding.range.clone(),
                        observations: vec![first],
                    });
                }
            }
        }
        self.previous = Some((scan, inventory));
    }
}

pub fn review(
    log: &impl Checkpoints,
    scan: i64,
    current: &Snapshot<Vec<Advisory>>,
) -> Result<Vec<Case>, HistoryError> {
    let mut timeline = Timeline::default();
    for point in log.previous(scan, current.generation)? {
        let inventory = snapshot(point.scan, point.collections, &mut vec![]);
        timeline.observe(
            point.scan,
            Some(point.generation),
            inventory,
            Some(&point.advisories),
        );
    }
    let inventory = snapshot(scan, log.composer_collections(scan)?, &mut vec![]);
    timeline.observe(scan, current.generation, inventory, current.data.as_deref());
    Ok(timeline.cases)
}
