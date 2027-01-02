use crate::evidence::{Evidence, Sources};
use crate::{
    collection::{Installation, Manager},
    history::{DeviceHistory, HistoryError},
    projects::Projects,
    report::Snapshot,
};
pub use stacklens_domain::{
    cvss::Severity,
    packages::{Gap, Index, Notice},
};

pub struct Risk<'a> {
    pub notice: &'a Notice,
    pub fixed: Option<String>,
    pub evidence: Vec<Evidence<'a>>,
}

impl Target {
    pub fn fixed_version(&self, notice: &Notice) -> Option<String> {
        self.version
            .as_deref()
            .and_then(|v| stacklens_domain::packages::PackageVersion::parse(self.manager, v))
            .and_then(|v| notice.fixed_for(&v))
            .map(|v| v.to_string())
    }
    pub fn risk<'a>(&self, notice: &'a Notice, sources: Sources<'a>) -> Risk<'a> {
        Risk {
            notice,
            fixed: self.fixed_version(notice),
            evidence: sources.for_aliases(&notice.aliases),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reason {
    NotSynced,
    FeedUnavailable,
    Assessment(Gap),
}

pub struct Check<'a> {
    pub reason: Option<Reason>,
    pub unverified: Vec<&'a str>,
    pub hits: Vec<&'a Notice>,
}

pub struct Target {
    pub scan: Option<i64>,
    pub project: Option<i64>,
    pub manager: Manager,
    pub name: String,
    pub version: Option<String>,
    pub scope: String,
    pub position: String,
    pub observed: i64,
    pub revision: Option<String>,
    pub inactive: bool,
}
pub fn targets(
    log: &impl Projects,
    device: Option<&DeviceHistory>,
) -> Result<Vec<Target>, HistoryError> {
    let mut result = vec![];
    if let Some(d) = device {
        for group in &d.groups {
            for asset in &group.observations.assets {
                if let Installation::Global {
                    manager,
                    environment,
                } = &asset.installation
                {
                    result.push(Target {
                        scan: Some(d.os.latest.id),
                        project: None,
                        manager: *manager,
                        name: asset.name.clone(),
                        version: asset.version.clone(),
                        scope: format!("Global · {environment}"),
                        position: asset.path.clone(),
                        observed: d.os.latest.unix_seconds,
                        revision: None,
                        inactive: false,
                    })
                }
            }
        }
    }
    for project in log.projects()? {
        let Some((id, scan)) = log.latest(project.id)? else {
            continue;
        };
        for lock in scan.locks {
            let manager = match lock.name.rsplit('/').next().unwrap_or_default() {
                "composer.lock" => Manager::Composer,
                "package-lock.json" => Manager::Npm,
                _ => continue,
            };
            for p in lock.packages {
                result.push(Target {
                    manager,
                    scan: Some(id),
                    project: Some(project.id),
                    name: p.name,
                    version: p.version,
                    scope: project.root.clone(),
                    position: format!("{} · {}", lock.name, p.position),
                    observed: scan.at,
                    revision: scan
                        .head
                        .as_ref()
                        .ok()
                        .map(|h| format!("Working tree · HEAD {h} unverified")),
                    inactive: !project.active,
                });
            }
        }
    }
    Ok(result)
}
impl Target {
    pub fn check<'a>(&self, feed: &'a Snapshot<Index>) -> Check<'a> {
        if let Some(index) = &feed.data {
            let result = index.assess(self.manager, &self.name, self.version.as_deref());
            Check {
                reason: result.gap.map(Reason::Assessment),
                hits: result.hits,
                unverified: result.unverified,
            }
        } else {
            let reason = if feed.error.is_some() {
                Reason::FeedUnavailable
            } else {
                Reason::NotSynced
            };
            Check {
                reason: Some(reason),
                hits: vec![],
                unverified: vec![],
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::SyncError;

    #[test]
    fn failed_sync_without_data_is_distinct_from_a_saved_check() {
        let package = Target {
            scan: Some(1),
            project: None,
            manager: Manager::Npm,
            name: "example".into(),
            version: Some("1.0.0".into()),
            scope: "global".into(),
            position: "npm".into(),
            observed: 1,
            revision: None,
            inactive: false,
        };
        let mut feed = Snapshot {
            id: "npm",
            url: "",
            attempted_at: None,
            error: None,
            generation: None,
            synced_at: None,
            stale: false,
            data: None,
        };
        assert_eq!(package.check(&feed).reason, Some(Reason::NotSynced));
        feed.attempted_at = Some(3);
        feed.error = Some(SyncError::Transport);
        assert_eq!(package.check(&feed).reason, Some(Reason::FeedUnavailable));
        feed.data = Some(Index {
            manager: Manager::Npm,
            packages: Default::default(),
        });
        feed.generation = Some(1);
        feed.synced_at = Some(2);
        assert_eq!(package.check(&feed).reason, None);
    }
}
