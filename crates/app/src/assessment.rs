//! Match Composer itself, never a same-named dependency or an unrelated formula.
pub use stacklens_domain::advisory::{Advisory, Impact, Interval, Patch, Version};
use stacklens_domain::asset::{Asset, Installation};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Affected,
    Clear,
    Unknown,
    Unsupported,
    Failed,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reason {
    Matched,
    OutsideRanges,
    Patched,
    CheckDistribution,
    MissingVersion,
    NoData,
    OtherProduct,
    ReadFailed,
}

pub enum Catalog<'a> {
    Available(&'a [Advisory]),
    Missing,
    Failed,
}

#[derive(Debug)]
pub struct Finding<'a> {
    pub advisory: &'a Advisory,
    pub range: &'a Interval,
    pub impact: Impact,
}

#[derive(Debug)]
pub struct Assessment<'a> {
    pub status: Status,
    pub reason: Reason,
    pub findings: Vec<Finding<'a>>,
}

/// Pass only confirmations for this exact installation and release.
pub fn assess<'a>(asset: &Asset, catalog: Catalog<'a>, backports: &[&str]) -> Assessment<'a> {
    let empty = |status, reason| Assessment {
        status,
        reason,
        findings: vec![],
    };
    let packaged = match &asset.installation {
        Installation::Manual if asset.name == "composer" => false,
        Installation::Homebrew { formula, .. }
            if formula == "composer" && asset.name == "composer" =>
        {
            true
        }
        _ => return empty(Status::Unsupported, Reason::OtherProduct),
    };
    let Some(version) = asset.version.as_deref().and_then(Version::parse) else {
        return empty(Status::Unknown, Reason::MissingVersion);
    };
    let records = match catalog {
        Catalog::Available(records) if !records.is_empty() => records,
        Catalog::Missing => return empty(Status::Unknown, Reason::NoData),
        _ => return empty(Status::Failed, Reason::ReadFailed),
    };
    let findings: Vec<_> = records
        .iter()
        .filter_map(|advisory| {
            let patch = if !packaged {
                Patch::Upstream
            } else if backports.contains(&advisory.id.as_str()) {
                Patch::ConfirmedBackport
            } else {
                Patch::Unknown
            };
            let (range, impact) = advisory.assess(version, patch)?;
            Some(Finding {
                advisory,
                range,
                impact,
            })
        })
        .collect();
    let (status, reason) = if findings.iter().any(|f| f.impact == Impact::Affected) {
        (Status::Affected, Reason::Matched)
    } else if findings.iter().any(|f| f.impact == Impact::Unverified) {
        (Status::Unknown, Reason::CheckDistribution)
    } else if findings.is_empty() {
        (Status::Clear, Reason::OutsideRanges)
    } else {
        (Status::Clear, Reason::Patched)
    };
    Assessment {
        status,
        reason,
        findings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn asset() -> Asset {
        Asset {
            name: "composer".into(),
            version: Some("2.10.0".into()),
            path: "/fixture/composer".into(),
            evidence: "PHAR".into(),
            installation: Installation::Manual,
            preferred: false,
            aliases: vec![],
        }
    }
    #[test]
    fn separates_all_states_and_requires_advisory_specific_patch_evidence() {
        let mut asset = asset();
        let items = [Advisory {
            cvss: None,
            updated: None,
            id: "GHSA-9hpw-685q-356f".into(),
            aliases: vec![],
            reference:
                "https://github.com/composer/composer/security/advisories/GHSA-9hpw-685q-356f"
                    .into(),
            ranges: vec![Interval {
                start: Some(Version(2, 9, 6)),
                end_exclusive: Some(Version(2, 11, 4)),
                fixed: Some(Version(2, 11, 4)),
            }],
        }];
        let check = |a: &Asset, b: &[&str]| assess(a, Catalog::Available(&items), b);
        assert_eq!(
            assess(&asset, Catalog::Missing, &[]).status,
            Status::Unknown
        );
        assert_eq!(assess(&asset, Catalog::Failed, &[]).status, Status::Failed);
        assert_eq!(
            assess(&asset, Catalog::Available(&[]), &[]).status,
            Status::Failed
        );
        let hit = check(&asset, &[]);
        assert_eq!(hit.status, Status::Affected);
        assert_eq!(hit.findings[0].advisory.reference, items[0].reference);
        assert_eq!(hit.findings[0].range.fixed, Some(Version(2, 11, 4)));
        asset.installation = Installation::Homebrew {
            prefix: "/brew".into(),
            formula: "composer".into(),
        };
        assert_eq!(
            check(&asset, &["different"]).reason,
            Reason::CheckDistribution
        );
        let patched = check(&asset, &[&items[0].id]);
        assert_eq!(patched.status, Status::Clear);
        assert_eq!(patched.reason, Reason::Patched);
        asset.version = Some("2.11.4".into());
        assert_eq!(check(&asset, &[]).reason, Reason::OutsideRanges);
        asset.version = None;
        assert_eq!(check(&asset, &[]).reason, Reason::MissingVersion);
        asset.installation = Installation::Homebrew {
            prefix: "/brew".into(),
            formula: "another".into(),
        };
        assert_eq!(check(&asset, &[]).status, Status::Unsupported);
    }
}
