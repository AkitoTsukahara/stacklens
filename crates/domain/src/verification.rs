//! Positive proof requires both a changed installation and a documented fix.
use crate::advisory::{Advisory, Interval, Version};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Match,
    Fixed,
    Returned,
    Unverified,
    DataChanged,
}

pub fn verify(
    previous: Version,
    previous_range: &Interval,
    installed: Option<Version>,
    current: Option<&Advisory>,
    changed_by_scan: bool,
    last: Verdict,
) -> Verdict {
    let Some(version) = installed else {
        return Verdict::Unverified;
    };
    let Some(advisory) = current else {
        return Verdict::DataChanged;
    };
    if advisory.ranges.iter().any(|range| range.contains(version)) {
        return if last == Verdict::Fixed || last == Verdict::Returned {
            Verdict::Returned
        } else {
            Verdict::Match
        };
    }
    if !advisory.ranges.contains(previous_range) {
        return Verdict::DataChanged;
    }
    if (changed_by_scan || last == Verdict::Fixed)
        && version > previous
        && previous_range.fixed.is_some_and(|v| version >= v)
    {
        Verdict::Fixed
    } else {
        Verdict::Unverified
    }
}

#[test]
fn never_infers_a_fix_from_catalog_changes_or_missing_observations() {
    use Verdict::*;
    let old = Version(2, 8, 1);
    let fixed = Version(2, 9, 0);
    let range = Interval {
        start: Some(old),
        end_exclusive: Some(fixed),
        fixed: Some(fixed),
    };
    let mut item = Advisory {
        id: "GHSA-a".into(),
        aliases: vec![],
        ranges: vec![range.clone()],
        reference: String::new(),
        cvss: None,
        updated: None,
    };
    assert_eq!(
        verify(old, &range, None, Some(&item), true, Match),
        Unverified
    );
    assert_eq!(
        verify(old, &range, Some(fixed), None, true, Match),
        DataChanged
    );
    assert_eq!(
        verify(old, &range, Some(fixed), Some(&item), false, Match),
        Unverified
    );
    assert_eq!(
        verify(old, &range, Some(fixed), Some(&item), true, Match),
        Fixed
    );
    assert_eq!(
        verify(old, &range, Some(old), Some(&item), true, Fixed),
        Returned
    );
    assert_eq!(
        verify(
            old,
            &range,
            Some(Version(2, 8, 0)),
            Some(&item),
            true,
            Match
        ),
        Unverified
    );
    item.ranges.clear();
    assert_eq!(
        verify(old, &range, Some(old), Some(&item), false, Match),
        DataChanged
    );
}
