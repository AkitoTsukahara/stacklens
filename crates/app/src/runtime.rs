use crate::{
    assessment::Version,
    collection::{FORMULAE, Installation},
    history::DeviceHistory,
    report::Snapshot,
};
pub use stacklens_domain::support::{Date, Phase, Runtime, Schedule};

pub struct RuntimeCheck<'a> {
    pub name: &'a str,
    pub path: &'a str,
    pub version: Option<&'a str>,
    pub series: Option<String>,
    pub source: &'static str,
    pub schedule: Option<&'a Schedule>,
    pub phase: Phase,
}

pub fn checks<'a>(
    history: Option<&'a DeviceHistory>,
    php: &'a Snapshot<Vec<Schedule>>,
    node: &'a Snapshot<Vec<Schedule>>,
    now: i64,
) -> Vec<RuntimeCheck<'a>> {
    let mut checks = vec![];
    let Some(history) = history else {
        return checks;
    };
    for group in history.groups.iter().filter(|g| g.source == FORMULAE) {
        for asset in &group.observations.assets {
            let Installation::Homebrew { formula, .. } = &asset.installation else {
                continue;
            };
            let (runtime, source) = match (asset.name.as_str(), formula.split('@').next()) {
                ("PHP", Some("php")) => (Runtime::Php, php),
                ("Node.js", Some("node")) => (Runtime::Node, node),
                _ => continue,
            };
            let version = asset.version.as_deref();
            let series = version.and_then(Version::parse).map(|v| runtime.series(v));
            let schedule = source.data.as_ref().and_then(|data| {
                data.iter()
                    .find(|row| row.runtime == runtime && Some(&row.series) == series.as_ref())
            });
            let phase = schedule.map_or(Phase::Unknown, |row| row.phase(now));
            checks.push(RuntimeCheck {
                name: &asset.name,
                path: &asset.path,
                version,
                series,
                source: source.id,
                schedule,
                phase,
            });
        }
    }
    checks
}
