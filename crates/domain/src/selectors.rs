//! A selector describes intent only. Never infer which installed binary is active.
use crate::advisory::Version;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub file: String,
    pub manager: String,
    pub tool: String,
    pub requested: Option<String>,
    pub installed: Vec<String>,
    pub incomplete: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Resolution {
    Unsupported,
    Incomplete,
    Missing,
    Ambiguous,
    Partial,
    Observed,
}
fn numeric(value: &str) -> bool {
    value.len() <= 32
        && (1..=3).contains(&value.split('.').count())
        && value
            .split('.')
            .all(|s| s.parse::<u32>().is_ok_and(|n| n.to_string() == s))
}
impl Selection {
    pub fn selector(value: &str) -> Option<String> {
        let value = value.strip_prefix('v').unwrap_or(value);
        numeric(value).then(|| value.into())
    }
    pub fn candidates(&self) -> Vec<&str> {
        let Some(want) = self.requested.as_ref() else {
            return vec![];
        };
        self.installed
            .iter()
            .filter(|v| {
                *v == want
                    || v.strip_prefix(want)
                        .is_some_and(|tail| tail.starts_with('.'))
            })
            .map(String::as_str)
            .collect()
    }
    pub fn resolution(&self) -> Resolution {
        let Some(want) = self.requested.as_deref() else {
            return Resolution::Unsupported;
        };
        if self.incomplete {
            return Resolution::Incomplete;
        }
        match self.candidates().len() {
            0 => Resolution::Missing,
            1 if Version::parse(want).is_some() => Resolution::Observed,
            1 => Resolution::Partial,
            _ => Resolution::Ambiguous,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_fuzzy_resolution() {
        let mut s = Selection {
            installed: vec!["20.1.0".into(), "20.2.0".into()],
            ..Default::default()
        };
        for (v, expected) in [
            ("lts/*", Resolution::Unsupported),
            ("2", Resolution::Missing),
            ("20", Resolution::Ambiguous),
            ("20.1", Resolution::Partial),
            ("v20.2.0", Resolution::Observed),
        ] {
            s.requested = Selection::selector(v);
            assert_eq!(s.resolution(), expected)
        }
        s.incomplete = true;
        assert_eq!(s.resolution(), Resolution::Incomplete)
    }
}
