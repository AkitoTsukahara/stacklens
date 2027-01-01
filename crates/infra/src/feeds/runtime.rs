use serde_json::Value;
use stacklens_app::catalog::{Feed, SyncError};
use stacklens_app::runtime::{Date, Runtime, Schedule};

pub struct PhpFeed;
pub struct NodeFeed;

impl Feed for PhpFeed {
    const ID: &str = "php";
    const URL: &str = "https://endoflife.date/api/v1/products/php/";
    type Data = Vec<Schedule>;
    fn decode(bytes: &[u8]) -> Result<Self::Data, SyncError> {
        decode(bytes, Runtime::Php).ok_or(SyncError::Invalid)
    }
}

impl Feed for NodeFeed {
    const ID: &str = "node";
    const URL: &str = "https://raw.githubusercontent.com/nodejs/Release/main/schedule.json";
    type Data = Vec<Schedule>;
    fn decode(bytes: &[u8]) -> Result<Self::Data, SyncError> {
        decode(bytes, Runtime::Node).ok_or(SyncError::Invalid)
    }
}

fn optional(value: &Value) -> Option<Option<Date>> {
    match value {
        Value::Null | Value::Bool(false) => Some(None),
        _ => Date::parse(value.as_str()?).map(Some),
    }
}

fn decode(bytes: &[u8], runtime: Runtime) -> Option<Vec<Schedule>> {
    let root: Value = serde_json::from_slice(bytes).ok()?;
    let mut rows = vec![];
    match runtime {
        Runtime::Php => {
            let product = &root["result"];
            if product["name"] != "php" {
                return None;
            }
            for release in product["releases"].as_array()? {
                let series = release["name"].as_str()?;
                let (major, minor) = series.split_once('.')?;
                if major.parse::<u32>().ok()? < 7 {
                    continue;
                }
                minor.parse::<u32>().ok()?;
                rows.push(Schedule {
                    runtime,
                    series: series.to_owned(),
                    start: Date::parse(release["releaseDate"].as_str()?)?,
                    transition: optional(&release["eoasFrom"])?,
                    end: optional(&release["eolFrom"])?,
                });
            }
        }
        Runtime::Node => {
            for (key, release) in root.as_object()? {
                let series = key.strip_prefix('v')?;
                if series.starts_with("0.") {
                    continue;
                }
                series.parse::<u32>().ok()?;
                rows.push(Schedule {
                    runtime,
                    series: series.to_owned(),
                    start: Date::parse(release["start"].as_str()?)?,
                    transition: optional(&release["maintenance"])?,
                    end: optional(&release["end"])?,
                });
            }
        }
    }
    rows.sort_by(|a, b| a.series.cmp(&b.series));
    (!rows.is_empty()
        && rows.iter().all(Schedule::valid)
        && !rows.windows(2).any(|p| p[0].series == p[1].series))
    .then_some(rows)
}

#[test]
fn malformed_dates_fail_but_unspecified_deadlines_stay_unknown() {
    assert!(PhpFeed::decode(br#"{"result":{"name":"php","releases":[{"name":"8.2","releaseDate":"2022-12-01","eolFrom":"2026-02-29"}]}}"#).is_err());
    assert!(
        NodeFeed::decode(
            br#"{"v22":{"start":"2024-01-01","maintenance":"2025-01-01","end":"2024-11-01"}}"#
        )
        .is_err()
    );
    let rows = NodeFeed::decode(br#"{"v27":{"start":"2027-04-22"}}"#).unwrap();
    assert!(rows[0].end.is_none());
}
