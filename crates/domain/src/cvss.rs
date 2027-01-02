//! CVSS v3.0/v3.1 base metrics, in tenths. FIRST v3.1 §7 and Appendix A.
//! https://www.first.org/cvss/v3.1/specification-document
use std::collections::BTreeMap;

pub fn base(vector: &str) -> Option<u8> {
    let mut parts = vector.split('/');
    if !matches!(parts.next()?, "CVSS:3.0" | "CVSS:3.1") {
        return None;
    }
    let mut m = BTreeMap::new();
    for part in parts {
        let (key, value) = part.split_once(':')?;
        if !matches!(key, "AV" | "AC" | "PR" | "UI" | "S" | "C" | "I" | "A")
            || m.insert(key, value).is_some()
        {
            return None;
        }
    }
    let changed = match *m.get("S")? {
        "C" => true,
        "U" => false,
        _ => return None,
    };
    let av = match *m.get("AV")? {
        "N" => 0.85,
        "A" => 0.62,
        "L" => 0.55,
        "P" => 0.2,
        _ => return None,
    };
    let ac = match *m.get("AC")? {
        "L" => 0.77,
        "H" => 0.44,
        _ => return None,
    };
    let pr = match *m.get("PR")? {
        "N" => 0.85,
        "L" if changed => 0.68,
        "H" if changed => 0.50,
        "L" => 0.62,
        "H" => 0.27,
        _ => return None,
    };
    let ui = match *m.get("UI")? {
        "N" => 0.85,
        "R" => 0.62,
        _ => return None,
    };
    let weight = |key: &str| match *m.get(key)? {
        "H" => Some(0.56),
        "L" => Some(0.22),
        "N" => Some(0.0),
        _ => None,
    };
    let iss: f64 = 1. - (1. - weight("C")?) * (1. - weight("I")?) * (1. - weight("A")?);
    let impact = if changed {
        7.52 * (iss - 0.029) - 3.25 * (iss - 0.02).powi(15)
    } else {
        6.42 * iss
    };
    if impact <= 0. {
        return Some(0);
    }
    let raw = (impact + 8.22 * av * ac * pr * ui) * if changed { 1.08 } else { 1. };
    Some(((raw.min(10.) * 100_000.).round() as u32).div_ceil(10_000) as u8)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Unknown,
    None,
    Low,
    Medium,
    High,
    Critical,
}
impl Severity {
    pub fn classify(score: Option<u8>, label: Option<&str>) -> Self {
        match score {
            Some(0) => Self::None,
            Some(1..=39) => Self::Low,
            Some(40..=69) => Self::Medium,
            Some(70..=89) => Self::High,
            Some(90..=100) => Self::Critical,
            Some(_) => Self::Unknown,
            None => match label {
                Some("LOW") => Self::Low,
                Some("MODERATE" | "MEDIUM") => Self::Medium,
                Some("HIGH") => Self::High,
                Some("CRITICAL") => Self::Critical,
                _ => Self::Unknown,
            },
        }
    }
}

#[test]
fn base_vectors_and_boundaries() {
    use Severity::*;
    for (v, n) in [
        ("3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H", 98),
        ("3.0/AV:N/AC:L/PR:N/UI:R/S:C/C:L/I:L/A:N", 61),
        ("3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:N", 0),
        ("3.1/AV:N/AC:L/PR:N/UI:N/S:C/C:H/I:H/A:H", 100),
    ] {
        assert_eq!(base(&format!("CVSS:{v}")), Some(n));
        assert!(base(&format!("CVSS:{v}/A:H")).is_none());
    }
    for v in [
        "CVSS:4.0/AV:N",
        "CVSS:3.1/AC:H",
        "CVSS:3.1/AV:Z/AC:L/PR:N/UI:N/S:C/C:H/I:H/A:H",
    ] {
        assert!(base(v).is_none())
    }
    assert_eq!(
        [0, 1, 39, 40, 69, 70, 89, 90, 100].map(|n| Severity::classify(Some(n), Option::None)),
        [
            None, Low, Low, Medium, Medium, High, High, Critical, Critical
        ]
    );
    assert_eq!(Severity::classify(Option::None, Some("MODERATE")), Medium);
    assert_eq!(Severity::classify(Option::None, Option::None), Unknown);
}
