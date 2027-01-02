use serde_json::Value;
use stacklens_app::catalog::{Feed, SyncError};
use stacklens_app::updates::{Release, Series};

pub struct MacFeed;
impl Feed for MacFeed {
    const ID: &str = "macos";
    const URL: &str = "https://sofafeed.macadmins.io/v2/macos_data_feed.json";
    type Data = Vec<Series>;
    fn decode(bytes: &[u8]) -> Result<Self::Data, SyncError> {
        let data: Value = serde_json::from_slice(bytes).map_err(|_| SyncError::Invalid)?;
        decode(&data).ok_or(SyncError::Invalid)
    }
}

fn release(row: &Value, major: u32) -> Option<Release> {
    if row["ProductName"] != "macOS" {
        return None;
    }
    let label = row["ProductVersion"].as_str()?;
    let version = Release::version(label)?;
    let primary = row["Build"].as_str()?;
    let builds = row["AllBuilds"]
        .as_array()?
        .iter()
        .map(|value| {
            let build = value.as_str()?;
            (!build.is_empty() && build.bytes().all(|b| b.is_ascii_alphanumeric()))
                .then(|| build.to_owned())
        })
        .collect::<Option<Vec<_>>>()?;
    if version.0 != major || !builds.iter().any(|b| b == primary) {
        return None;
    }
    // SOFA publishes the release day in UTC. Never substitute the feed sync time.
    let released = row["ReleaseDate"].as_str().and_then(|s| {
        let day = s.strip_suffix("T00:00:00Z").unwrap_or(s);
        stacklens_app::runtime::Date::parse(day).map(|date| date.midnight_utc())
    });
    let security = row["UniqueCVEsCount"].as_u64().is_some_and(|n| n > 0)
        || row["CVEs"].as_object().is_some_and(|m| !m.is_empty())
        || row["ActivelyExploitedCVEs"]
            .as_array()
            .is_some_and(|a| !a.is_empty());
    Some(Release {
        released,
        security,
        version,
        label: label.to_owned(),
        builds,
    })
}

fn decode(root: &Value) -> Option<Vec<Series>> {
    let mut lines = vec![];
    let mut seen = std::collections::BTreeSet::new();
    for item in root["OSVersions"].as_array()? {
        let major = item["OSVersion"]
            .as_str()?
            .split_whitespace()
            .last()?
            .parse()
            .ok()?;
        if !seen.insert(major) {
            return None;
        }
        let latest = release(&item["Latest"], major)?;
        let mut history = vec![];
        for row in item["SecurityReleases"].as_array()? {
            // Older SOFA entries lack builds. Do not infer them from the version.
            if row["ReleaseType"] != "OS"
                || (row["Build"] == "" && row["AllBuilds"].as_array()?.is_empty())
            {
                continue;
            }
            let past = release(row, major)?;
            if past.version > latest.version {
                return None;
            }
            history.push(past);
        }
        lines.push(Series { latest, history });
    }
    (!lines.is_empty()).then_some(lines)
}

#[test]
fn excludes_buildless_history_and_rejects_mismatched_series() {
    let mut root = serde_json::json!({"OSVersions":[{
        "OSVersion":"Sequoia 15",
        "Latest":{"ProductName":"macOS","ProductVersion":"15.2","Build":"24C1","AllBuilds":["24C1","24C2"]},
        "SecurityReleases":[{"ReleaseType":"OS","Build":"","AllBuilds":[]}]
    }]});
    let rows = decode(&root).unwrap();
    assert_eq!(rows[0].latest.builds.len(), 2);
    assert!(rows[0].history.is_empty());
    let latest = &mut root["OSVersions"][0]["Latest"];
    latest["ReleaseDate"] = "2024-02-29T00:00:00Z".into();
    latest["CVEs"] = serde_json::json!({"CVE-example": false});
    let update = release(latest, 15).unwrap();
    assert_eq!(update.released, Some(1_709_164_800));
    assert!(update.security);
    latest["ReleaseDate"] = "2025-02-29".into();
    assert_eq!(release(latest, 15).unwrap().released, None);
    root["OSVersions"][0]["OSVersion"] = "Tahoe 26".into();
    assert!(decode(&root).is_none());
}
