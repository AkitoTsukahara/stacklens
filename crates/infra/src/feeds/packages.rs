//! Extract only GHSA package ranges. No disk extraction or requests per package.
use serde_json::Value;
use stacklens_app::catalog::{
    Feed,
    SyncError::{self, Invalid, TooLarge},
};
use stacklens_domain::{
    asset::Manager,
    cvss::{Severity, base},
    packages::{Index, Notice, PackageVersion, Range},
};
use std::io::{Cursor, Read};
pub struct Packagist;
pub struct Npm;
macro_rules! ecosystem {
    ($ty:ty,$manager:expr,$id:literal,$ecosystem:literal,$mb:literal) => {
        impl Feed for $ty {
            type Data = Index;
            const ID: &'static str = $id;
            const URL: &'static str = concat!(
                "https://osv-vulnerabilities.storage.googleapis.com/",
                $ecosystem,
                "/all.zip"
            );
            const DOWNLOAD_LIMIT: usize = $mb * 1024 * 1024;
            fn prepare(bytes: Vec<u8>) -> Result<Vec<u8>, SyncError> {
                extract(bytes, $ecosystem)
            }
            fn decode(bytes: &[u8]) -> Result<Index, SyncError> {
                decode(bytes, $manager)
            }
        }
    };
}
ecosystem!(Packagist, Manager::Composer, "packagist", "Packagist", 64);
ecosystem!(Npm, Manager::Npm, "npm", "npm", 384);

// Keep the cache small and independently decodable from the archive format.
type Events = Vec<(String, String)>;
type LegacyRow = (String, String, Vec<String>, Vec<Events>);
type Row = (
    String,
    String,
    Vec<String>,
    Vec<Events>,
    Option<u8>,
    Option<String>,
);
fn score(value: &Value) -> Option<u8> {
    value
        .as_array()?
        .iter()
        .filter(|v| v["type"] == "CVSS_V3")
        .filter_map(|v| base(v["score"].as_str()?))
        .max()
}
fn extract(bytes: Vec<u8>, ecosystem: &str) -> Result<Vec<u8>, SyncError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| Invalid)?;
    if archive.len() > 500_000 {
        return Err(TooLarge);
    }
    let mut rows = Vec::<Row>::new();
    let mut total = 0;
    for i in 0..archive.len() {
        let file = archive.by_index(i).map_err(|_| Invalid)?;
        if !file.name().map_err(|_| Invalid)?.starts_with("GHSA-")
            || !file.name().map_err(|_| Invalid)?.ends_with(".json")
        {
            continue;
        }
        let filename = file.name().map_err(|_| Invalid)?.into_owned();
        let mut data = vec![];
        file.take(1024 * 1024 + 1)
            .read_to_end(&mut data)
            .map_err(|_| Invalid)?;
        total += data.len();
        if data.len() > 1024 * 1024 || total > 128 * 1024 * 1024 {
            return Err(TooLarge);
        }
        let doc: Value = serde_json::from_slice(&data).map_err(|_| Invalid)?;
        if !doc["withdrawn"].is_null() {
            continue;
        }
        let id = doc["id"].as_str().ok_or(Invalid)?;
        if filename != format!("{id}.json") {
            return Err(Invalid);
        }
        let aliases: Vec<String> = doc["aliases"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|s| s.starts_with("CVE-") || s.starts_with("GHSA-"))
            .map(str::to_owned)
            .collect();
        for item in doc["affected"].as_array().ok_or(Invalid)? {
            if item["package"]["ecosystem"] != ecosystem {
                continue;
            }
            let name = item["package"]["name"].as_str().ok_or(Invalid)?;
            let mut ranges = vec![];
            for r in item["ranges"].as_array().into_iter().flatten() {
                let mut events = vec![];
                if matches!(r["type"].as_str(), Some("SEMVER" | "ECOSYSTEM")) {
                    for event in r["events"].as_array().ok_or(Invalid)? {
                        let o = event.as_object().filter(|v| v.len() == 1).ok_or(Invalid)?;
                        let (key, val) = o.iter().next().ok_or(Invalid)?;
                        events.push((key.clone(), val.as_str().ok_or(Invalid)?.into()));
                    }
                }
                ranges.push(events);
            }
            let severity = if item["severity"].is_array() {
                &item["severity"]
            } else {
                &doc["severity"]
            };
            let cvss = score(severity);
            let label = doc["database_specific"]["severity"]
                .as_str()
                .filter(|s| s.len() <= 12 && cvss.is_none())
                .map(str::to_owned);
            rows.push((name.into(), id.into(), aliases.clone(), ranges, cvss, label));
        }
    }
    serde_json::to_vec(&rows).map_err(|_| Invalid)
}
fn decode(bytes: &[u8], manager: Manager) -> Result<Index, SyncError> {
    let rows: Vec<Row> = serde_json::from_slice(bytes)
        .or_else(|_| {
            serde_json::from_slice::<Vec<LegacyRow>>(bytes).map(|old| {
                old.into_iter()
                    .map(|(n, id, a, r)| (n, id, a, r, None, None))
                    .collect()
            })
        })
        .map_err(|_| Invalid)?;
    let mut index = Index {
        manager,
        packages: Default::default(),
    };
    for (name, id, aliases, events, cvss, label) in rows {
        if !manager.valid_name(&name) {
            continue;
        }
        if !id.starts_with("GHSA-")
            || !std::iter::once(&id)
                .chain(&aliases)
                .all(|s| s.len() <= 80 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        {
            return Err(Invalid);
        }
        if cvss.is_some_and(|n| n > 100) {
            return Err(Invalid);
        }
        let mut notice = Notice {
            cvss,
            severity: Severity::classify(cvss, label.as_deref()),
            id,
            aliases,
            ranges: vec![],
            incomplete: events.is_empty(),
        };
        for group in events {
            if let Some(ranges) = intervals(manager, group) {
                notice.ranges.extend(ranges)
            } else {
                notice.incomplete = true
            }
        }
        index.packages.entry(name).or_default().push(notice);
    }
    // Multiple affected blocks for the same product and GHSA describe one advisory.
    for notices in index.packages.values_mut() {
        notices.sort_by(|a, b| a.id.cmp(&b.id));
        notices.dedup_by(|a, b| {
            if a.id != b.id {
                return false;
            }
            b.ranges.append(&mut a.ranges);
            b.aliases.append(&mut a.aliases);
            b.aliases.sort();
            b.aliases.dedup();
            b.incomplete |= a.incomplete;
            b.cvss = b.cvss.max(a.cvss);
            b.severity = b.severity.max(a.severity);
            true
        })
    }
    if index.packages.is_empty() {
        return Err(Invalid);
    }
    Ok(index)
}
fn intervals(manager: Manager, events: Events) -> Option<Vec<Range>> {
    let mut start = None;
    let mut out = vec![];
    for (event, value) in events {
        match event.as_str() {
            "introduced" if start.is_none() => {
                start = Some(if value == "0" {
                    None
                } else {
                    Some(PackageVersion::parse(manager, &value)?)
                })
            }
            "fixed" | "last_affected" => {
                let start = start.take()?;
                let end = PackageVersion::parse(manager, &value)?;
                if start.as_ref().is_some_and(|s| s > &end) {
                    return None;
                }
                out.push(Range {
                    start,
                    end: Some(end),
                    inclusive: event == "last_affected",
                });
            }
            _ => return None,
        }
    }
    if let Some(start) = start {
        out.push(Range {
            start,
            end: None,
            inclusive: false,
        })
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sqlite::SqliteLog;
    use stacklens_app::catalog::{Download, offline, refresh};
    use std::io::Write;
    struct Fixture;
    impl Download for Fixture {
        fn get(&self, url: &'static str, limit: usize) -> Result<Vec<u8>, SyncError> {
            assert_eq!(
                url,
                "https://osv-vulnerabilities.storage.googleapis.com/Packagist/all.zip"
            );
            assert_eq!(limit, Packagist::DOWNLOAD_LIMIT);
            let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
            z.start_file("GHSA-test.json", zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(br#"{"id":"GHSA-test","severity":[{"type":"CVSS_V3","score":"CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H"}],"aliases":["CVE-2020-1234"],"affected":[{"package":{"ecosystem":"Packagist","name":"a/b"},"ranges":[{"type":"ECOSYSTEM","events":[{"introduced":"0"},{"fixed":"2.0.0"}]}]},{"package":{"ecosystem":"npm","name":"other"}}]}"#).unwrap();
            Ok(z.finish().unwrap().into_inner())
        }
    }
    #[test]
    fn offline_cache_respects_ecosystem_and_version() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let mut log = SqliteLog::open(&path).unwrap();
        for t in [20, 21] {
            refresh::<Packagist>(&Fixture, &mut log, t).unwrap()
        }
        drop(log);
        let db = SqliteLog::open_read_only(&path).unwrap().unwrap();
        let index = offline::<Packagist>(&db).unwrap().current.unwrap().data;
        assert_eq!(index.packages.len(), 1);
        let check = |v| index.assess(Manager::Composer, "a/b", Some(v));
        assert_eq!(check("v1.0.0").hits[0].cvss, Some(98));
        assert_eq!(check("v1.0.0").hits[0].severity, Severity::Critical);
        assert_eq!(check("v1.0.0").hits[0].aliases[0], "CVE-2020-1234");
        assert!(check("2.0.0").hits.is_empty());
        assert!(check("dev-main").gap.is_some());
        assert!(Npm::prepare(vec![1, 2]).is_err());
    }
    #[test]
    fn npm_prerelease_ranges_respect_package_and_series_boundaries() {
        let index=decode(br#"[
            ["demo","GHSA-a",[],[[["introduced","4.0.0-rc.1"],["fixed","4.3.9"]]],null,null],
            ["demo","GHSA-a",[],[[["introduced","5.0.0-beta.1"],["fixed","5.1.8"]]],null,null],
            ["demo","GHSA-b",[],[[["introduced","8.4.0-beta.1"],["fixed","8.4.0-beta.2"]]],null,null],
            ["demo","GHSA-c",[],[[["introduced","1.0.0-next.2"],["last_affected","1.0.0-next.24"]]],null,null],
            ["broken","GHSA-d",[],[[["introduced","1.0.0-01"],["fixed","3.0.0"]]],null,null]
        ]"#,Manager::Npm).unwrap();
        let check = |v| index.assess(Manager::Npm, "demo", Some(v));
        for v in [
            "4.0.0-rc.1",
            "5.0.0-beta.1",
            "5.1.7",
            "8.4.0-beta.1",
            "1.0.0-next.24",
        ] {
            assert_eq!(check(v).hits.len(), 1, "{v}");
            assert_eq!(check(v).gap, None);
        }
        for v in [
            "4.3.9",
            "5.1.8",
            "5.2.1",
            "8.4.0-beta.2",
            "8.4.0",
            "8.4.6",
            "1.0.0-next.25",
        ] {
            assert!(check(v).hits.is_empty(), "{v}");
            assert_eq!(check(v).gap, None);
        }
        let beta = PackageVersion::parse(Manager::Npm, "8.4.0-beta.1").unwrap();
        assert_eq!(
            check("8.4.0-beta.1").hits[0]
                .fixed_for(&beta)
                .unwrap()
                .to_string(),
            "8.4.0-beta.2"
        );
        assert_eq!(
            index
                .assess(Manager::Npm, "broken", Some("1.2.3"))
                .unverified,
            ["GHSA-d"]
        );
    }
    #[test]
    fn legacy_and_multiple_intervals() {
        let old = decode(
            br#"[["a","GHSA-x",[],[[["introduced","0"]]]]]"#,
            Manager::Npm,
        )
        .unwrap();
        assert_eq!(old.packages["a"][0].severity, Severity::Unknown);
        let index=decode(br#"[["a","GHSA-x",[],[[["introduced","0"],["fixed","1.2.0"]]],null,"HIGH"],["a","GHSA-x",[],[[["introduced","2.0.0"],["fixed","2.1.0"]]],null,"HIGH"]]"#,Manager::Npm).unwrap();
        assert_eq!(index.packages["a"].len(), 1);
        let hit = &index.packages["a"][0];
        assert_eq!(hit.severity, Severity::High);
        for (version, fixed) in [("1.1.0", "1.2.0"), ("2.0.0", "2.1.0")] {
            assert_eq!(
                hit.fixed_for(&PackageVersion::parse(Manager::Npm, version).unwrap()),
                PackageVersion::parse(Manager::Npm, fixed).as_ref()
            );
        }
    }
    #[test]
    #[ignore = "optional local copies of public OSV archives"]
    fn archive_smoke() {
        for (file, eco, m) in [
            ("Packagist.zip", "Packagist", Manager::Composer),
            ("npm.zip", "npm", Manager::Npm),
        ] {
            let bytes = std::fs::read(
                std::path::Path::new(&std::env::var_os("OSV_FIXTURES").unwrap()).join(file),
            )
            .unwrap();
            let cache = extract(bytes, eco).unwrap();
            eprintln!("{eco} {} bytes", cache.len());
            assert!(cache.len() < stacklens_app::catalog::LIMIT);
            assert!(decode(&cache, m).unwrap().packages.len() > 100)
        }
    }
}
