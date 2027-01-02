//! Package precedence only. The original string stays on the observation.
//! https://semver.org/spec/v2.0.0.html#spec-item-11
use super::{Manager, Version, stable};
use std::fmt;

// Variant order follows SemVer. Canonical decimal identifiers compare by
// digit count and then by ASCII digits, without a machine integer conversion.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Identifier {
    Number(usize, String),
    Text(String),
}
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Stage {
    Prerelease(Vec<Identifier>),
    Release,
}
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct PackageVersion(Version, Stage);

impl From<Version> for PackageVersion {
    fn from(v: Version) -> Self {
        Self(v, Stage::Release)
    }
}
fn valid(part: &str) -> bool {
    !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
impl PackageVersion {
    pub fn parse(manager: Manager, value: &str) -> Option<Self> {
        if manager == Manager::Composer {
            return stable(manager, value).map(Into::into);
        }
        if value.len() > 256 {
            return None;
        }
        let mut main = value;
        if let Some((prefix, build)) = value.split_once('+') {
            if !build.split('.').all(valid) {
                return None;
            }
            main = prefix; // Build metadata does not change precedence.
        }
        let Some((core, pre)) = main.split_once('-') else {
            return stable(manager, main).map(Into::into);
        };
        let mut ids = vec![];
        for part in pre.split('.') {
            if !valid(part) {
                return None;
            }
            if part.bytes().all(|b| b.is_ascii_digit()) {
                if part.len() > 1 && part.starts_with('0') {
                    return None;
                }
                ids.push(Identifier::Number(part.len(), part.into()));
            } else {
                ids.push(Identifier::Text(part.into()));
            }
        }
        Some(Self(stable(manager, core)?, Stage::Prerelease(ids)))
    }
}
impl fmt::Display for PackageVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)?;
        if let Stage::Prerelease(parts) = &self.1 {
            for (i, part) in parts.iter().enumerate() {
                let (Identifier::Number(_, text) | Identifier::Text(text)) = part;
                write!(f, "{}{text}", if i == 0 { '-' } else { '.' })?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn npm_semver_precedence_is_independent_of_build_metadata() {
        let parse = |s| PackageVersion::parse(Manager::Npm, s).unwrap();
        let ordered = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-beta.9999999999999999999999999",
            "1.0.0-next.24",
            "1.0.0-rc.1",
            "1.0.0",
            "1.0.1-alpha",
        ];
        for pair in ordered.windows(2) {
            assert!(parse(pair[0]) < parse(pair[1]));
            assert_eq!(parse(pair[0]).to_string(), pair[0]);
        }
        assert_eq!(parse("1.0.0+build.01"), parse("1.0.0"));
        assert_eq!(parse("1.0.0-pre-1+build"), parse("1.0.0-pre-1"));
    }
    #[test]
    fn ambiguous_and_unsupported_versions_remain_unverified() {
        for bad in [
            "1.0.0-01",
            "1.0.0-rc..1",
            "1.0.0-",
            "1.0.0+",
            "1.0.0+a+b",
            "1.0.0-b a",
            "v1.0.0",
            "01.0.0",
            "file:../foo",
            "1.0.0-α",
            "1.0",
        ] {
            assert!(PackageVersion::parse(Manager::Npm, bad).is_none(), "{bad}");
        }
        assert!(PackageVersion::parse(Manager::Composer, "v1.0.0-rc.1").is_none());
        assert!(PackageVersion::parse(Manager::Composer, "v1.0.0").is_some());
    }
}
