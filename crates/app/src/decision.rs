//! A user's decision never changes the observed impact.
use crate::{
    assessment::Advisory,
    catalog::{CatalogStore, Feed},
    history::{ScanLog, latest_inventory},
    report::{composer, snapshot},
};
pub use stacklens_domain::decision::{Decision, Status};

#[derive(Debug, PartialEq, Eq)]
pub struct Target {
    pub scan: i64,
    pub generation: i64,
    pub path: String,
    pub advisory: String,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub target: Target,
    pub at: i64,
    pub decision: Decision,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Stale,
    Storage,
}

pub trait Decisions {
    /// Append only if the scan and public data generation are still current.
    /// An exact replay of the latest decision for this observation is a successful no-op.
    fn append_decision(&mut self, event: &Entry) -> Result<(), Error>;
    /// Newest first. Reading an older database must not initialize tables.
    fn decisions(&self) -> Result<Vec<Entry>, Error>;
}

pub fn record<F: Feed<Data = Vec<Advisory>>>(
    store: &mut (impl Decisions + ScanLog + CatalogStore),
    event: Entry,
) -> Result<(), Error> {
    let history = latest_inventory(store).map_err(|_| Error::Storage)?;
    let source = snapshot::<F>(Some(store), event.at);
    let copies = composer(history.as_ref(), &source);
    record_checked(store, event, &copies)
}

fn record_checked(
    store: &mut impl Decisions,
    event: Entry,
    copies: &[crate::report::CopyCheck<'_>],
) -> Result<(), Error> {
    let t = &event.target;
    let valid = copies.iter().any(|c| {
        c.scan_id == t.scan
            && c.generation == Some(t.generation)
            && c.path == t.path
            && c.assessment
                .findings
                .iter()
                .any(|f| f.advisory.id == t.advisory)
    });
    if !valid {
        return Err(Error::Stale);
    }
    store.append_decision(&event)
}

#[test]
fn stale_requests_do_not_write_and_store_errors_are_visible() {
    use crate::assessment::{
        Assessment, Finding, Impact, Interval, Reason, Status as ImpactStatus,
    };
    struct Refuse(usize);
    impl Decisions for Refuse {
        fn append_decision(&mut self, _: &Entry) -> Result<(), Error> {
            self.0 += 1;
            Err(Error::Storage)
        }
        fn decisions(&self) -> Result<Vec<Entry>, Error> {
            Ok(vec![])
        }
    }
    let mut store = Refuse(0);
    let advisory = Advisory {
        id: "GHSA-test".into(),
        aliases: vec![],
        ranges: vec![Interval {
            start: None,
            end_exclusive: None,
            fixed: None,
        }],
        reference: String::new(),
        cvss: None,
        updated: None,
    };
    let copies = [crate::report::CopyCheck {
        path: "/fixture",
        scan_id: 1,
        generation: Some(2),
        guidance: None,
        assessment: Assessment {
            status: ImpactStatus::Affected,
            reason: Reason::Matched,
            findings: vec![Finding {
                advisory: &advisory,
                range: &advisory.ranges[0],
                impact: Impact::Affected,
            }],
        },
    }];
    let event = |scan| Entry {
        target: Target {
            scan,
            generation: 2,
            path: "/fixture".into(),
            advisory: advisory.id.clone(),
        },
        at: 1,
        decision: Decision::new(Status::Done, "", None, 1).unwrap(),
    };
    assert_eq!(
        record_checked(&mut store, event(2), &copies),
        Err(Error::Stale)
    );
    assert_eq!(store.0, 0);
    assert_eq!(
        record_checked(&mut store, event(1), &copies),
        Err(Error::Storage)
    );
    assert_eq!(store.0, 1);
}
