use crate::advisory::Version;
use crate::asset::Manager;
use std::collections::BTreeMap;
mod version;
pub use version::PackageVersion;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub cvss: Option<u8>,
    pub severity: crate::cvss::Severity,
    pub id: String,
    pub aliases: Vec<String>,
    pub ranges: Vec<Range>,
    pub incomplete: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Range {
    pub start: Option<PackageVersion>,
    pub end: Option<PackageVersion>,
    pub inclusive: bool,
}
impl Range {
    fn contains(&self, v: &PackageVersion) -> bool {
        self.start.as_ref().is_none_or(|s| v >= s)
            && self
                .end
                .as_ref()
                .is_none_or(|e| v < e || (self.inclusive && v == e))
    }
}

impl Notice {
    /// An upstream boundary for this interval only. Never infer a patch from last_affected.
    pub fn fixed_for(&self, v: &PackageVersion) -> Option<&PackageVersion> {
        let mut matches = self.ranges.iter().filter(|r| r.contains(v));
        let first = matches.next()?;
        let fix = first.end.as_ref()?;
        (!first.inclusive
            && matches.all(|r| !r.inclusive && r.end.as_ref() == Some(fix))
            && !self.ranges.iter().any(|r| r.contains(fix)))
        .then_some(fix)
    }
}
pub fn stable(manager: Manager, value: &str) -> Option<Version> {
    let value = if manager == Manager::Composer {
        value.strip_prefix('v').unwrap_or(value)
    } else {
        value
    };
    let v = Version::parse(value)?;
    (v.to_string() == value).then_some(v)
}
pub struct Index {
    pub manager: Manager,
    pub packages: BTreeMap<String, Vec<Notice>>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    Version,
    Identity,
    Ranges,
}
#[derive(Debug)]
pub struct Matches<'a> {
    pub gap: Option<Gap>,
    pub unverified: Vec<&'a str>,
    pub hits: Vec<&'a Notice>,
}
impl Index {
    pub fn assess(&self, manager: Manager, name: &str, version: Option<&str>) -> Matches<'_> {
        let Some(v) = version.and_then(|s| PackageVersion::parse(manager, s)) else {
            return Matches {
                gap: Some(Gap::Version),
                hits: vec![],
                unverified: vec![],
            };
        };
        if manager != self.manager || !manager.valid_name(name) {
            return Matches {
                gap: Some(Gap::Identity),
                hits: vec![],
                unverified: vec![],
            };
        }
        let mut result = Matches {
            gap: None,
            unverified: vec![],
            hits: vec![],
        };
        for notice in self.packages.get(name).into_iter().flatten() {
            if notice.incomplete || notice.ranges.is_empty() {
                result.gap = Some(Gap::Ranges);
                result.unverified.push(&notice.id);
            }
            if notice.ranges.iter().any(|r| r.contains(&v)) {
                result.hits.push(notice);
            }
        }
        result.unverified.sort_unstable();
        result.unverified.dedup();
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ecosystem_and_boundaries() {
        let m = Manager::Npm;
        let mut index = Index {
            manager: m,
            packages: BTreeMap::from([(
                "@org/tool".into(),
                vec![Notice {
                    id: "a".into(),
                    cvss: None,
                    severity: crate::cvss::Severity::Unknown,
                    aliases: vec![],
                    incomplete: false,
                    ranges: vec![Range {
                        start: Some(Version(1, 0, 0).into()),
                        end: Some(Version(2, 0, 0).into()),
                        inclusive: false,
                    }],
                }],
            )]),
        };
        let check = |s| index.assess(m, "@org/tool", Some(s));
        assert_eq!(
            check("1.0.0").hits[0].fixed_for(&Version(1, 0, 0).into()),
            Some(&Version(2, 0, 0).into())
        );
        assert_eq!(check("1.0.0").hits.len(), 1);
        assert!(check("2.0.0").hits.is_empty());
        assert_eq!(check("2.0.0-beta.1").hits.len(), 1);
        for v in ["2.0.0-beta.01", "file:../local", "1.0", "01.0.0"] {
            assert_eq!(check(v).gap, Some(Gap::Version))
        }
        assert_eq!(
            index
                .assess(Manager::Composer, "@org/tool", Some("1.0.0"))
                .gap,
            Some(Gap::Identity)
        );
        assert_eq!(check("1.0.0").gap, None);
        index.packages.get_mut("@org/tool").unwrap()[0].ranges[0].inclusive = true;
        index.packages.get_mut("@org/tool").unwrap()[0].incomplete = true;
        let entries = index.packages.get_mut("@org/tool").unwrap();
        for _ in 0..2 {
            entries.push(Notice {
                id: "b".into(),
                cvss: None,
                severity: crate::cvss::Severity::Unknown,
                aliases: vec![],
                incomplete: false,
                ranges: vec![],
            });
        }
        let partial = index.assess(m, "@org/tool", Some("2.0.0"));
        assert_eq!(partial.unverified, ["a", "b"]);
        assert_eq!(partial.hits[0].fixed_for(&Version(2, 0, 0).into()), None);
        assert_eq!(partial.hits.len(), 1);
        assert_eq!(partial.gap, Some(Gap::Ranges));
        let no_hit = index.assess(m, "@org/tool", Some("3.0.0"));
        assert_eq!(no_hit.unverified, ["a", "b"]);
        assert!(no_hit.hits.is_empty());
        assert_eq!(no_hit.gap, Some(Gap::Ranges));
    }
}
