//! A report always uses the displayed scan and one validated edition per source.
use crate::assessment::{Advisory, Assessment, Catalog, assess};
use crate::catalog::{CatalogStore, Feed, State, SyncError, offline};
use crate::history::DeviceHistory;

pub struct Snapshot<T> {
    pub id: &'static str,
    pub url: &'static str,
    pub attempted_at: Option<i64>,
    pub error: Option<SyncError>,
    pub generation: Option<i64>,
    pub synced_at: Option<i64>,
    pub stale: bool,
    pub data: Option<T>,
}

fn stale(now: i64, at: i64) -> bool {
    now < at || now.saturating_sub(at) >= 7 * 86400
}

pub fn snapshot<F: Feed>(log: Option<&impl CatalogStore>, now: i64) -> Snapshot<F::Data> {
    let state = log
        .map(offline::<F>)
        .transpose()
        .unwrap_or_else(|_| {
            Some(State {
                error: Some(SyncError::Invalid),
                ..Default::default()
            })
        })
        .unwrap_or_default();
    let synced_at = state.current.as_ref().map(|e| e.synced_at);
    Snapshot {
        id: F::ID,
        url: F::URL,
        attempted_at: state.attempted_at,
        error: state.error,
        generation: state.current.as_ref().map(|e| e.generation),
        synced_at,
        stale: synced_at.is_some_and(|at| stale(now, at)),
        data: state.current.map(|e| e.data),
    }
}

pub struct CopyCheck<'a> {
    pub scan_id: i64,
    pub generation: Option<i64>,
    pub path: &'a str,
    pub assessment: Assessment<'a>,
    pub guidance: Option<crate::guidance::Guidance>,
}

pub fn composer<'a>(
    history: Option<&'a DeviceHistory>,
    source: &'a Snapshot<Vec<Advisory>>,
) -> Vec<CopyCheck<'a>> {
    let Some(h) = history else { return vec![] };
    let Some(copies) = &h.composer else {
        return vec![];
    };
    copies
        .assets
        .iter()
        .map(|asset| {
            let catalog = match &source.data {
                Some(entries) => Catalog::Available(entries),
                None if source.error.is_some() => Catalog::Failed,
                None => Catalog::Missing,
            };
            CopyCheck {
                scan_id: h.os.latest.id,
                generation: source.generation,
                path: &asset.path,
                assessment: assess(asset, catalog, &[]),
                guidance: crate::guidance::guidance(asset),
            }
        })
        .collect()
}

#[test]
fn flags_a_week_old_or_inconsistent_clock() {
    assert!(!stale(7 * 86400 - 1, 0));
    assert!(stale(7 * 86400, 0));
    assert!(stale(0, 1));
}
