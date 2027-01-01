//! Stable upstream releases only. Distribution patches apply to a specific advisory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    pub fn parse(value: &str) -> Option<Self> {
        let mut parts = value.split('.');
        let mut part = || {
            let n = parts.next()?;
            if !n.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            n.parse().ok()
        };
        let result = Self(part()?, part()?, part()?);
        parts.next().is_none().then_some(result)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interval {
    pub start: Option<Version>,
    pub end_exclusive: Option<Version>,
    pub fixed: Option<Version>,
}

impl Interval {
    pub fn contains(&self, v: Version) -> bool {
        self.start.is_none_or(|start| v >= start) && self.end_exclusive.is_none_or(|end| v < end)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Advisory {
    /// Upstream base score in tenths. Absence is distinct from 0.0.
    pub cvss: Option<u8>,
    pub updated: Option<String>,
    pub id: String,
    pub aliases: Vec<String>,
    pub reference: String,
    pub ranges: Vec<Interval>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Patch {
    Upstream,
    ConfirmedBackport,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Impact {
    Affected,
    Backported,
    Unverified,
}

impl Advisory {
    pub fn assess(&self, version: Version, patch: Patch) -> Option<(&Interval, Impact)> {
        let range = self.ranges.iter().find(|r| r.contains(version))?;
        Some((
            range,
            match patch {
                Patch::Upstream => Impact::Affected,
                Patch::ConfirmedBackport => Impact::Backported,
                Patch::Unknown => Impact::Unverified,
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_release_boundaries_are_numeric_and_exclude_the_fix() {
        let range = Interval {
            start: Some(Version(2, 9, 6)),
            end_exclusive: Some(Version(2, 11, 4)),
            fixed: Some(Version(2, 11, 4)),
        };
        for (value, expected) in [
            ("2.9.5", false),
            ("2.9.6", true),
            ("2.10.0", true),
            ("2.11.3", true),
            ("2.11.4", false),
        ] {
            assert_eq!(
                range.contains(Version::parse(value).unwrap()),
                expected,
                "{value}"
            );
        }
        for bad in [
            "2.9",
            "2.9.6-rc1",
            "2.9.6.1",
            "2.9.+6",
            "2..1",
            "2.1.999999999999",
        ] {
            assert_eq!(Version::parse(bad), None);
        }
    }
}
