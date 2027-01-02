//! Suppress only the current action. The underlying findings remain available.
use crate::{
    Inventory,
    collection::composer_inventory,
    decision::{self, Decision, Error, Status},
    history::{DeviceHistory, ScanLog},
    package_decision, packages,
    priority::{Kind, Task},
};

pub fn package<'a>(
    entries: &'a [package_decision::Entry],
    task: &Task,
    target: &packages::Target,
    now: i64,
) -> Option<&'a Decision> {
    let advisory = task.advisory.as_deref()?;
    let version = target.version.as_deref()?;
    let latest = entries.iter().find(|entry| {
        entry.advisory == advisory
            && entry.source == task.source
            && entry.name == target.name
            && entry.scope == target.scope
            && entry.position == target.position
            && entry.version == version
    })?;
    latest.decision.on_hold(now).then_some(&latest.decision)
}

pub fn composer<'a>(
    entries: &'a [decision::Entry],
    task: &Task,
    history: &DeviceHistory,
    log: &impl ScanLog,
    now: i64,
) -> Option<&'a Decision> {
    let advisory = task.advisory.as_deref()?;
    let latest = entries
        .iter()
        .find(|entry| entry.target.advisory == advisory && entry.target.path == task.path)?;
    if !latest.decision.on_hold(now) {
        return None;
    }
    // Composer decisions refer to the original inventory through their scan ID.
    if latest.target.scan != history.os.latest.id {
        let old = composer_inventory(log.collections(latest.target.scan).ok()?)?;
        let current = history
            .composer
            .as_ref()?
            .assets
            .iter()
            .find(|a| a.path == task.path)?;
        if current.version.is_none()
            || !old.assets.iter().any(|a| {
                a.path == task.path
                    && a.version == current.version
                    && a.installation == current.installation
            })
        {
            return None;
        }
    }
    Some(&latest.decision)
}

// Updates without an advisory do not have a Composer or package decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub source: String,
    pub path: String,
    pub name: String,
    pub installed: String,
    pub security: bool,
}

impl Update {
    pub fn for_task(task: &Task, history: &DeviceHistory) -> Option<Self> {
        let (installed, security) = match task.kind {
            Kind::Update { security, .. } if task.source == "macos" => {
                let Inventory::Observed(os) = &history.os.latest.result else {
                    return None;
                };
                (format!("{} {}", os.version(), os.build()), security)
            }
            // The runtime task name includes the exact installed version.
            Kind::EndOfLife if matches!(task.source, "php" | "node") => (task.name.clone(), false),
            _ => return None,
        };
        Some(Self {
            source: task.source.into(),
            path: task.path.clone(),
            name: task.name.clone(),
            installed,
            security,
        })
    }
}

pub trait Store {
    fn update_holds(&self) -> Result<Vec<(Update, Decision)>, Error>;
    /// Verify scan and catalog generation in the same transaction as the write.
    fn set_hold(
        &mut self,
        update: &Update,
        scan: i64,
        generation: i64,
        decision: &Decision,
        at: i64,
    ) -> Result<(), Error>;
}

pub struct Request {
    pub scan: i64,
    pub generation: i64,
    pub source: String,
    pub name: String,
    pub path: String,
    pub decision: Decision,
    pub at: i64,
}

pub fn record(
    store: &mut impl Store,
    request: Request,
    history: &DeviceHistory,
    tasks: &[Task],
) -> Result<(), Error> {
    if !matches!(request.decision.status, Status::Accepted | Status::Open) {
        return Err(Error::Invalid);
    }
    if history.os.latest.id != request.scan {
        return Err(Error::Stale);
    }
    let target = tasks
        .iter()
        .find(|t| t.name == request.name && t.source == request.source && t.path == request.path)
        .and_then(|t| Update::for_task(t, history))
        .ok_or(Error::Stale)?;
    store.set_hold(
        &target,
        request.scan,
        request.generation,
        &request.decision,
        request.at,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{Attempt, OsHistory};
    use stacklens_domain::MacOsRelease;

    #[test]
    fn device_holds_are_bound_to_a_specific_update_and_scan() {
        #[derive(Default)]
        struct Memory(Vec<Update>);
        impl Store for Memory {
            fn update_holds(&self) -> Result<Vec<(Update, Decision)>, Error> {
                Ok(vec![])
            }
            fn set_hold(
                &mut self,
                u: &Update,
                _: i64,
                _: i64,
                _: &Decision,
                _: i64,
            ) -> Result<(), Error> {
                self.0.push(u.clone());
                Ok(())
            }
        }
        let history = DeviceHistory {
            os: OsHistory {
                latest: Attempt {
                    id: 1,
                    source: "fixture".into(),
                    unix_seconds: 0,
                    result: Inventory::Observed(MacOsRelease::parse("15.1", "24B1").unwrap()),
                },
                last_success: None,
            },
            composer: None,
            groups: vec![],
        };
        let task = |security| Task {
            source: "macos",
            name: "macOS 15.2".into(),
            kind: Kind::Update {
                security,
                released: None,
            },
            package: None,
            advisory: None,
            path: String::new(),
        };
        let request = |scan| Request {
            source: "macos".into(),
            name: "macOS 15.2".into(),
            path: String::new(),
            scan,
            generation: 1,
            decision: Decision::new(Status::Accepted, "test", Some("1970-01-02"), 0).unwrap(),
            at: 0,
        };
        let mut db = Memory::default();
        assert_eq!(
            record(&mut db, request(2), &history, &[task(false)]),
            Err(Error::Stale)
        );
        assert_eq!(
            record(&mut db, request(1), &history, &[]),
            Err(Error::Stale)
        );
        assert!(db.0.is_empty());
        record(&mut db, request(1), &history, &[task(false)]).unwrap();
        assert_ne!(db.0[0], Update::for_task(&task(true), &history).unwrap());
        assert!(request(1).decision.on_hold(86399));
        assert!(!request(1).decision.on_hold(86400));
    }
}
