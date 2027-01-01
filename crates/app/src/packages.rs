use crate::{
    collection::{Installation, Manager},
    history::{DeviceHistory, HistoryError},
    projects::Projects,
    report::Snapshot,
};
pub use stacklens_domain::packages::{Index, Matches, Notice};
pub struct Target {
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
        let Some(scan) = log.latest(project.id)? else {
            continue;
        };
        for lock in scan.locks {
            let manager = match lock.name.as_str() {
                "composer.lock" => Manager::Composer,
                "package-lock.json" => Manager::Npm,
                _ => continue,
            };
            for p in lock.packages {
                result.push(Target {
                    manager,
                    name: p.name,
                    version: p.version,
                    scope: project.root.clone(),
                    position: format!("{} · {}", lock.name, p.position),
                    observed: scan.at,
                    revision: scan
                        .head
                        .as_ref()
                        .map(|h| format!("Working tree · HEAD {h} unverified")),
                    inactive: !project.active,
                });
            }
        }
    }
    Ok(result)
}
impl Target {
    pub fn check<'a>(&self, feed: &'a Snapshot<Index>) -> Matches<'a> {
        feed.data
            .as_ref()
            .map(|i| i.assess(self.manager, &self.name, self.version.as_deref()))
            .unwrap_or_default()
    }
}
