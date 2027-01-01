use serde_json::Value;
use stacklens_app::assessment::{Advisory, Interval, Version};
use stacklens_app::catalog::{Feed, SyncError};
use std::collections::{BTreeMap, BTreeSet};

pub struct ComposerFeed;

impl Feed for ComposerFeed {
    type Data = Vec<Advisory>;
    const ID: &str = "composer";
    const URL: &str =
        "https://api.github.com/repos/composer/composer/security-advisories?per_page=100";

    fn decode(bytes: &[u8]) -> Result<Self::Data, SyncError> {
        let items: Vec<Value> = serde_json::from_slice(bytes).map_err(|_| SyncError::Invalid)?;
        // A full page might have a successor. Never label a partial snapshot complete.
        if items.len() >= 100 {
            return Err(SyncError::Invalid);
        }
        parse(&items).ok_or(SyncError::Invalid)
    }
}

fn parse(items: &[Value]) -> Option<Vec<Advisory>> {
    let mut records = BTreeMap::new();
    let mut withdrawn = BTreeSet::new();
    for item in items {
        let id = item["ghsa_id"].as_str()?;
        if !id.starts_with("GHSA-") || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return None;
        }
        match item.get("withdrawn_at")? {
            Value::Null => (),
            Value::String(date) if !date.is_empty() => {
                withdrawn.insert(id);
                continue;
            }
            _ => return None,
        }
        if item["state"] != "published" {
            return None;
        }
        let reference = format!("https://github.com/composer/composer/security/advisories/{id}");
        if item["html_url"] != reference {
            return None;
        }
        let mut aliases = BTreeSet::new();
        for alias in item["identifiers"].as_array()? {
            let value = alias["value"].as_str()?;
            if value != id {
                aliases.insert(value.to_owned());
            }
        }
        if let Some(cve) = item["cve_id"].as_str() {
            aliases.insert(cve.into());
        }
        let mut ranges = vec![];
        let targets = item["vulnerabilities"].as_array()?;
        if targets.is_empty() {
            return None;
        }
        for target in targets {
            let package = &target["package"];
            if package["ecosystem"].as_str()? != "composer"
                || package["name"].as_str()? != "composer/composer"
            {
                continue;
            }
            let mut fixes = match target.get("patched_versions")? {
                Value::Null => vec![],
                Value::String(s) if s.trim().is_empty() => vec![],
                Value::String(s) => s
                    .split(',')
                    .map(|v| Version::parse(v.trim()))
                    .collect::<Option<Vec<_>>>()?,
                _ => return None,
            };
            for clause in target["vulnerable_version_range"].as_str()?.split("||") {
                let mut range = interval(clause)?;
                // The upstream list of fixes is not necessarily in branch order.
                if let Some(pos) = fixes.iter().position(|v| Some(*v) == range.end_exclusive) {
                    range.fixed = Some(fixes.remove(pos));
                }
                ranges.push(range);
            }
            if !fixes.is_empty() {
                return None;
            }
        }
        if ranges.is_empty() {
            continue;
        }
        ranges.sort_by_key(|r| r.start);
        if ranges
            .windows(2)
            .any(|pair| match (pair[0].end_exclusive, pair[1].start) {
                (Some(a), Some(b)) => a > b,
                _ => true,
            })
        {
            return None;
        }
        let cvss = match &item["cvss"]["score"] {
            Value::Null => None,
            score => {
                let tenths = score.as_f64()? * 10.;
                if !(0.0..=100.).contains(&tenths) || tenths.fract() != 0. {
                    return None;
                }
                Some(tenths as u8)
            }
        };
        let updated = item["updated_at"].as_str().and_then(super::evidence::date);
        let record = Advisory {
            cvss,
            updated,
            id: id.into(),
            reference,
            aliases: aliases.into_iter().collect(),
            ranges,
        };
        if records.get(id).is_some_and(|old| old != &record) {
            return None;
        }
        records.insert(id, record);
    }
    records.retain(|id, _| !withdrawn.contains(id));
    (!records.is_empty()).then(|| records.into_values().collect())
}

fn bound(value: &str) -> Option<Version> {
    let value = value.trim();
    if value.split('.').count() == 2 {
        Version::parse(&format!("{value}.0"))
    } else {
        Version::parse(value)
    }
}

fn interval(clause: &str) -> Option<Interval> {
    let (mut start, mut end) = (None, None);
    for part in clause.split(',').map(str::trim) {
        if let Some(v) = part.strip_prefix(">=") {
            if start.replace(bound(v)?).is_some() {
                return None;
            }
        } else {
            let v = part.strip_prefix('<')?;
            if end.replace(bound(v)?).is_some() {
                return None;
            }
        }
    }
    if matches!((start,end),(Some(a),Some(b)) if a>=b) {
        return None;
    }
    Some(Interval {
        start,
        end_exclusive: end,
        fixed: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn record() -> Value {
        json!({
            "ghsa_id":"GHSA-test-1234-5678","withdrawn_at":null,"state":"published",
            "html_url":"https://github.com/composer/composer/security/advisories/GHSA-test-1234-5678",
            "identifiers":[{"value":"CVE-2000-0001"}],
            "vulnerabilities":[{"package":{"ecosystem":"composer","name":"composer/composer"},
                "vulnerable_version_range":"<1.10.27 || >=2.0,<2.2.21 || >=2.3,<2.6.4",
                "patched_versions":"2.6.4, 2.2.21, 1.10.27"}]
        })
    }
    #[test]
    fn matches_fixes_by_branch_and_deduplicates() {
        use stacklens_app::assessment::Patch;
        let item = record();
        let data = parse(&[item.clone(), item]).unwrap();
        assert_eq!(data.len(), 1);
        assert_eq!(data[0].aliases, ["CVE-2000-0001"]);
        let (range, _) = data[0].assess(Version(2, 2, 20), Patch::Upstream).unwrap();
        assert_eq!(range.fixed, Some(Version(2, 2, 21)));
        assert!(data[0].assess(Version(2, 2, 21), Patch::Upstream).is_none());
    }
    #[test]
    fn withdrawn_or_incomplete_is_never_an_empty_success() {
        let mut gone = record();
        gone["withdrawn_at"] = json!("2026-02-01T00:00:00Z");
        assert!(parse(&[gone, record()]).is_none());
        for bad in [
            "",
            "*",
            "<2.0,>=3.0",
            "<=1.0",
            "<2.1 ||",
            "<2.0 || >=1.0,<3.0",
        ] {
            let mut item = record();
            item["vulnerabilities"][0]["vulnerable_version_range"] = json!(bad);
            item["vulnerabilities"][0]["patched_versions"] = Value::Null;
            assert!(parse(&[item]).is_none(), "{bad}");
        }
        let mut other = record();
        other["vulnerabilities"][0]["package"]["name"] = json!("vendor/composer");
        assert!(parse(&[other]).is_none());
        assert!(ComposerFeed::decode(b"[]").is_err());
        assert!(ComposerFeed::decode(&serde_json::to_vec(&vec![record(); 100]).unwrap()).is_err());
    }
}
