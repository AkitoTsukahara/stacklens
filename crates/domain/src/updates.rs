//! Product versions are ordered numerically. Builds identify variants, not an ordering.
use crate::{MacOsRelease, advisory::Version};

#[derive(Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub label: String,
    pub builds: Vec<String>,
    pub released: Option<i64>,
    pub security: bool,
}

impl Release {
    pub fn version(s: &str) -> Option<Version> {
        if s.split('.').count() == 2 {
            Version::parse(&format!("{s}.0"))
        } else {
            Version::parse(s)
        }
    }
    fn includes(&self, v: Version, build: &str) -> bool {
        self.version == v && self.builds.iter().any(|b| b == build)
    }
}

#[derive(Debug)]
pub struct Series {
    pub latest: Release,
    pub history: Vec<Release>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Status {
    Current,
    Candidate,
    UnknownBuild,
    UnknownSeries,
    NoData,
    Failed,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Update<'a> {
    pub status: Status,
    pub same_series: Option<&'a Release>,
    pub migration: Option<&'a Release>,
}

impl Update<'_> {
    pub fn unknown(status: Status) -> Self {
        Self {
            status,
            same_series: None,
            migration: None,
        }
    }
}

pub fn compare<'a>(installed: &MacOsRelease, catalog: &'a [Series]) -> Update<'a> {
    let Some(version) = Release::version(installed.version()) else {
        return Update::unknown(Status::UnknownSeries);
    };
    let Some(line) = catalog
        .iter()
        .find(|line| line.latest.version.0 == version.0)
    else {
        return Update::unknown(Status::UnknownSeries);
    };
    let current = line.latest.includes(version, installed.build());
    let previous = version < line.latest.version
        && line
            .history
            .iter()
            .any(|r| r.includes(version, installed.build()));
    if !current && !previous {
        return Update::unknown(Status::UnknownBuild);
    }
    let migration = catalog
        .iter()
        .map(|s| &s.latest)
        .filter(|r| r.version.0 > version.0)
        .max_by_key(|r| r.version);
    Update {
        status: if current {
            Status::Current
        } else {
            Status::Candidate
        },
        same_series: previous.then_some(&line.latest),
        migration,
    }
}

#[test]
fn matches_build_pairs_and_separates_major_upgrades() {
    let release = |label: &str, builds: &[&str]| Release {
        version: Release::version(label).unwrap(),
        label: label.into(),
        released: None,
        security: false,
        builds: builds.iter().map(|s| s.to_string()).collect(),
    };
    let data = [
        Series {
            latest: release("15.10", &["24H1", "24H2"]),
            history: vec![release("15.9", &["24G9"])],
        },
        Series {
            latest: release("26.1", &["25B2"]),
            history: vec![],
        },
    ];
    let check = |v: &str, b: &str| compare(&MacOsRelease::parse(v, b).unwrap(), &data);
    let old = check("15.9", "24G9");
    assert_eq!(old.status, Status::Candidate);
    assert_eq!(old.same_series.unwrap().label, "15.10");
    assert_eq!(old.migration.unwrap().label, "26.1");
    for build in ["24H1", "24H2"] {
        let result = check("15.10.0", build);
        assert_eq!(result.status, Status::Current);
        assert!(result.same_series.is_none());
    }
    assert!(check("26.1", "25B2").migration.is_none());
    for (v, b) in [("15.9", "24H1"), ("15.10", "24H3"), ("15.11", "24G9")] {
        assert_eq!(check(v, b), Update::unknown(Status::UnknownBuild));
    }
    assert_eq!(check("14.2", "23C4").status, Status::UnknownSeries);
}
