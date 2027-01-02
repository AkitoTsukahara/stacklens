//! Local decisions belong to one package position. The observed version,
//! scan and generation identify the evidence used for this decision.
use crate::{
    catalog::{CatalogStore, Feed},
    decision::{Decision, Error},
    history::{ScanLog, latest_inventory},
    packages::{self, Index, Target},
    projects::Projects,
    report::{Snapshot, snapshot},
};

#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub source: String,
    pub scope: String,
    pub position: String,
    pub name: String,
    pub version: String,
    pub scan: i64,
    pub generation: i64,
    pub advisory: String,
    pub at: i64,
    pub decision: Decision,
}
pub trait Store {
    /// Recheck the latest active scan and feed generation atomically with the append.
    /// Repeating the same decision for that observation is a successful no-op.
    fn append_package_decision(&mut self, event: &Entry, project: Option<i64>)
    -> Result<(), Error>;
    fn package_decisions(&self) -> Result<Vec<Entry>, Error>;
}
pub fn record<F: Feed<Data = Index>>(
    store: &mut (impl Store + CatalogStore + ScanLog + Projects),
    event: Entry,
) -> Result<(), Error> {
    let history = latest_inventory(store).map_err(|_| Error::Storage)?;
    let packages = packages::targets(store, history.as_ref()).map_err(|_| Error::Storage)?;
    let feed = snapshot::<F>(Some(store), event.at);
    record_checked(store, &event, &packages, &feed)
}
fn record_checked(
    store: &mut impl Store,
    event: &Entry,
    packages: &[Target],
    feed: &Snapshot<Index>,
) -> Result<(), Error> {
    if feed.id != event.source || feed.generation != Some(event.generation) {
        return Err(Error::Stale);
    }
    let target = packages
        .iter()
        .find(|p| {
            !p.inactive
                && p.scan == Some(event.scan)
                && p.scope == event.scope
                && p.position == event.position
                && p.name == event.name
                && p.version.as_ref() == Some(&event.version)
                && p.check(feed).hits.iter().any(|h| h.id == event.advisory)
        })
        .ok_or(Error::Stale)?;
    store.append_package_decision(event, target.project)
}

#[test]
fn reject_unverified_inactive_and_replaced_observations_before_writing() {
    use crate::{
        collection::Manager,
        decision::Status,
        packages::{Notice, Severity},
    };
    use stacklens_domain::packages::Range;
    #[derive(Default)]
    struct Fake(usize);
    impl Store for Fake {
        fn append_package_decision(
            &mut self,
            _: &Entry,
            project: Option<i64>,
        ) -> Result<(), Error> {
            assert_eq!(project, Some(2));
            self.0 += 1;
            Err(Error::Storage)
        }
        fn package_decisions(&self) -> Result<Vec<Entry>, Error> {
            Ok(vec![])
        }
    }
    let mut store = Fake::default();
    let mut event = Entry {
        source: "npm".into(),
        scope: "/demo".into(),
        position: "lock".into(),
        name: "demo".into(),
        version: "1.0.0".into(),
        scan: 4,
        generation: 3,
        advisory: "GHSA-test".into(),
        at: 1,
        decision: Decision::new(Status::Done, "", None, 1).unwrap(),
    };
    let mut packages = [Target {
        scan: Some(4),
        project: Some(2),
        scope: event.scope.clone(),
        position: event.position.clone(),
        name: event.name.clone(),
        version: Some(event.version.clone()),
        manager: Manager::Npm,
        observed: 1,
        revision: None,
        inactive: true,
    }];
    let mut feed = Snapshot {
        id: "npm",
        url: "",
        generation: Some(3),
        synced_at: Some(1),
        attempted_at: Some(1),
        error: None,
        stale: false,
        data: Some(Index {
            manager: Manager::Npm,
            packages: [(
                "demo".into(),
                vec![Notice {
                    id: "GHSA-test".into(),
                    aliases: vec![],
                    incomplete: false,
                    cvss: None,
                    severity: Severity::Unknown,
                    ranges: vec![Range {
                        start: None,
                        end: None,
                        inclusive: false,
                    }],
                }],
            )]
            .into(),
        }),
    };
    assert_eq!(
        record_checked(&mut store, &event, &packages, &feed),
        Err(Error::Stale)
    );
    packages[0].inactive = false;
    event.scan = 3;
    assert_eq!(
        record_checked(&mut store, &event, &packages, &feed),
        Err(Error::Stale)
    );
    event.scan = 4;
    assert_eq!(
        record_checked(&mut store, &event, &packages, &feed),
        Err(Error::Storage)
    );
    feed.data = None;
    assert_eq!(
        record_checked(&mut store, &event, &packages, &feed),
        Err(Error::Stale)
    );
    assert_eq!(store.0, 1);
}
