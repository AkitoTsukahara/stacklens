use flate2::read::MultiGzDecoder;
use serde_json::Value;
use stacklens_app::{
    catalog::{Feed, SyncError},
    evidence::{Epss, Kev, is_cve},
    runtime::Date,
};
use std::{
    collections::BTreeMap,
    io::Read,
    sync::{Arc, Mutex},
};

pub struct EpssFeed;
pub struct KevFeed;

pub(super) fn date(raw: &str) -> Option<String> {
    let day = raw.split_once('T').map_or(raw, |(day, _)| day);
    Date::parse(day)?;
    Some(day.into())
}

pub(super) fn daily_url(url: &str) -> bool {
    url.strip_prefix("https://epss.empiricalsecurity.com/epss_scores-")
        .and_then(|s| s.strip_suffix(".csv.gz"))
        .and_then(Date::parse)
        .is_some()
}

type Cache = Mutex<Option<(Vec<u8>, Arc<Epss>)>>;
static LAST: Cache = Mutex::new(None);
impl Feed for EpssFeed {
    const ID: &str = "epss";
    const URL: &str = "https://epss.empiricalsecurity.com/epss_scores-current.csv.gz";
    type Data = Arc<Epss>;
    fn decode(bytes: &[u8]) -> Result<Self::Data, SyncError> {
        // Avoid repeatedly expanding the global feed on every dashboard read.
        let mut cache = LAST.lock().map_err(|_| SyncError::Invalid)?;
        if let Some((payload, data)) = &*cache
            && payload == bytes
        {
            return Ok(data.clone());
        }
        const MAX: u64 = 24 * 1024 * 1024;
        let mut csv = String::new();
        MultiGzDecoder::new(bytes)
            .take(MAX + 1)
            .read_to_string(&mut csv)
            .map_err(|_| SyncError::Invalid)?;
        if csv.len() as u64 > MAX {
            return Err(SyncError::TooLarge);
        }
        let data = Arc::new(parse_csv(&csv).ok_or(SyncError::Invalid)?);
        *cache = Some((bytes.to_owned(), data.clone()));
        Ok(data)
    }
}
fn unit(s: &str) -> Option<f64> {
    let n = s.parse::<f64>().ok()?;
    (0.0..=1.0).contains(&n).then_some(n)
}

fn parse_csv(csv: &str) -> Option<Epss> {
    let mut lines = csv.lines();
    let date = date(
        lines
            .next()?
            .strip_prefix("#model_version:")?
            .split_once(",score_date:")?
            .1,
    )?;
    if lines.next()? != "cve,epss,percentile" {
        return None;
    }
    let mut probabilities = BTreeMap::new();
    for line in lines {
        let mut fields = line.split(',');
        let cve = fields.next()?;
        let probability = unit(fields.next()?)?;
        unit(fields.next()?)?;
        if !is_cve(cve)
            || fields.next().is_some()
            || probabilities.insert(cve.into(), probability).is_some()
        {
            return None;
        }
    }
    (!probabilities.is_empty()).then_some(Epss {
        date,
        probabilities,
    })
}

impl Feed for KevFeed {
    const ID: &str = "kev";
    const URL: &str =
        "https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities.json";
    type Data = Kev;
    fn decode(bytes: &[u8]) -> Result<Self::Data, SyncError> {
        let root: Value = serde_json::from_slice(bytes).map_err(|_| SyncError::Invalid)?;
        parse_kev(&root).ok_or(SyncError::Invalid)
    }
}
fn parse_kev(root: &Value) -> Option<Kev> {
    let released = date(root["dateReleased"].as_str()?)?;
    let rows = root["vulnerabilities"].as_array()?;
    if rows.is_empty() || root["count"].as_u64()? != rows.len() as u64 {
        return None;
    }
    let mut added = BTreeMap::new();
    for row in rows {
        let cve = row["cveID"].as_str()?;
        let day = date(row["dateAdded"].as_str()?)?;
        if !is_cve(cve) || added.insert(cve.into(), day).is_some() {
            return None;
        }
    }
    Some(Kev {
        date: released,
        added,
    })
}

#[test]
fn restricts_redirect_and_rejects_corruption_and_missing_values() {
    assert!(daily_url(
        "https://epss.empiricalsecurity.com/epss_scores-2026-01-02.csv.gz"
    ));
    assert!(!daily_url(
        "https://example.org/epss_scores-2026-01-02.csv.gz"
    ));
    assert!(!daily_url(
        "https://epss.empiricalsecurity.com/epss_scores-2026-02-30.csv.gz"
    ));
    let header = "#model_version:v4,score_date:2026-01-02T00:00:00Z\ncve,epss,percentile\n";
    for value in ["", "NaN", "1.1", "-1"] {
        assert!(parse_csv(&format!("{header}CVE-2026-1234,{value},0.4")).is_none());
    }
    assert!(EpssFeed::decode(b"not gzip").is_err());
    assert!(
        KevFeed::decode(br#"{"dateReleased":"2026-01-01","count":1,"vulnerabilities":[]}"#)
            .is_err()
    );
}
