#![forbid(unsafe_code)]
pub mod advisory;

pub mod asset;
pub mod cooldown;
pub mod cvss;
pub mod decision;
pub mod diff;
pub mod packages;
pub mod priority;
pub mod selectors;
pub mod support;
pub mod updates;
pub mod verification;
/// Keep version and build together. A partial observation cannot identify a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacOsRelease {
    version: String,
    build: String,
}

impl MacOsRelease {
    pub fn parse(version: &str, build: &str) -> Option<Self> {
        let (version, build) = (version.trim(), build.trim());
        if !(2..=3).contains(&version.split('.').count())
            || version
                .split('.')
                .any(|n| n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()))
            || build.is_empty()
            || !build.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return None;
        }
        Some(Self {
            version: version.into(),
            build: build.into(),
        })
    }

    pub fn version(&self) -> &str {
        &self.version
    }
    pub fn build(&self) -> &str {
        &self.build
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_command_output() {
        let release = MacOsRelease::parse("15.2.1\n", "24C101\n").unwrap();
        assert_eq!((release.version(), release.build()), ("15.2.1", "24C101"));
    }

    #[test]
    fn rejects_incomplete_or_malformed_releases() {
        for (v, b) in [
            ("", "A"),
            ("15..2", "A"),
            ("15.2", " "),
            ("15.x", "A"),
            ("15.2", "a\nb"),
        ] {
            assert!(MacOsRelease::parse(v, b).is_none());
        }
    }
}
