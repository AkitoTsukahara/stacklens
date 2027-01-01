use crate::advisory::Version;
use crate::asset::Manager;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub id: String,
    pub aliases: Vec<String>,
    pub ranges: Vec<Range>,
    pub incomplete: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Range {
    pub start: Option<Version>,
    pub end: Option<Version>,
    pub inclusive: bool,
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
#[derive(Debug, Default)]
pub struct Matches<'a> {
    pub complete: bool,
    pub hits: Vec<&'a Notice>,
}
impl Index {
    pub fn assess(&self, manager: Manager, name: &str, version: Option<&str>) -> Matches<'_> {
        let Some(v) = version.and_then(|s| stable(manager, s)) else {
            return Matches::default();
        };
        if manager != self.manager || !manager.valid_name(name) {
            return Matches::default();
        }
        let mut result = Matches {
            complete: true,
            hits: vec![],
        };
        for notice in self.packages.get(name).into_iter().flatten() {
            if notice.incomplete || notice.ranges.is_empty() {
                result.complete = false
            }
            if notice.ranges.iter().any(|r| {
                r.start.is_none_or(|s| v >= s)
                    && r.end.is_none_or(|e| v < e || (r.inclusive && v == e))
            }) {
                result.hits.push(notice);
            }
        }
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
                    aliases: vec![],
                    incomplete: false,
                    ranges: vec![Range {
                        start: Some(Version(1, 0, 0)),
                        end: Some(Version(2, 0, 0)),
                        inclusive: false,
                    }],
                }],
            )]),
        };
        let check = |s| index.assess(m, "@org/tool", Some(s));
        assert_eq!(check("1.0.0").hits.len(), 1);
        assert!(check("2.0.0").hits.is_empty());
        for v in ["2.0.0-beta.1", "file:../local", "1.0", "01.0.0"] {
            assert!(!check(v).complete)
        }
        assert!(
            !index
                .assess(Manager::Composer, "@org/tool", Some("1.0.0"))
                .complete
        );
        index.packages.get_mut("@org/tool").unwrap()[0].ranges[0].inclusive = true;
        assert_eq!(index.assess(m, "@org/tool", Some("2.0.0")).hits.len(), 1)
    }
}
