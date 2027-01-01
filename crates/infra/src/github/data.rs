use super::{GitHub, ReadApi};
use serde_json::Value;
use stacklens_app::github::{
    Failure::{self, Invalid},
    Result, Slug,
    data::*,
};
use std::collections::{BTreeMap, BTreeSet};

impl Fetch for GitHub {
    fn fetch(&self, repo: &Slug, source: Source) -> Result<Data> {
        fetch(self, repo, source)
    }
}
fn fetch(api: &impl ReadApi, repo: &Slug, source: Source) -> Result<Data> {
    match source {
        Source::Sbom => {
            let response = api.get(repo, "/dependency-graph/sbom")?;
            sbom(repo, &response.body["sbom"])
        }
        Source::Alerts => {
            let mut alerts = BTreeMap::new();
            let mut seen = BTreeSet::new();
            let mut suffix = "/dependabot/alerts?per_page=100".to_string();
            for _ in 0..100 {
                let page = api.get(repo, &suffix)?;
                for item in page
                    .body
                    .as_array()
                    .filter(|a| a.len() <= 100)
                    .ok_or(Invalid)?
                {
                    let alert = alert(item)?;
                    alerts.insert(alert.number, alert);
                }
                let Some(cursor) = page.next else {
                    return Ok(Data::Alerts(alerts.into_values().collect()));
                };
                if !seen.insert(cursor.clone()) {
                    return Err(Invalid);
                }
                suffix = format!("/dependabot/alerts?per_page=100&after={cursor}");
            }
            Err(Failure::Limit)
        }
    }
}
// Only copy an opaque cursor, never follow server-provided URLs.
pub(super) fn next(headers: &str) -> Result<Option<String>> {
    for line in headers.lines() {
        let Some((header, value)) = line.split_once(':') else {
            continue;
        };
        if !header.eq_ignore_ascii_case("link") {
            continue;
        }
        for link in value.split(',') {
            if !link.contains("rel=\"next\"") {
                continue;
            }
            let url = link.split_once('>').ok_or(Invalid)?.0;
            let query = url.split_once('?').ok_or(Invalid)?.1;
            let cursor = query
                .split('&')
                .find_map(|s| s.strip_prefix("after="))
                .ok_or(Invalid)?;
            if cursor.is_empty()
                || cursor.len() > 1024
                || !cursor
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-+=%./".contains(&b))
            {
                return Err(Invalid);
            }
            return Ok(Some(cursor.to_owned()));
        }
    }
    Ok(None)
}
fn field(value: &Value) -> Result<String> {
    value
        .as_str()
        .filter(|v| {
            !v.is_empty()
                && v.len() <= 512
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"@./-_+ ".contains(&b))
        })
        .map(String::from)
        .ok_or(Invalid)
}
fn sbom(repo: &Slug, doc: &Value) -> Result<Data> {
    if !doc["name"]
        .as_str()
        .is_some_and(|n| n.eq_ignore_ascii_case(repo.name()))
        || !doc["spdxVersion"]
            .as_str()
            .is_some_and(|v| v.starts_with("SPDX-2."))
    {
        return Err(Invalid);
    }
    let mut packages = vec![];
    for pkg in doc["packages"]
        .as_array()
        .filter(|a| a.len() <= 50000)
        .ok_or(Invalid)?
    {
        let key = field(&pkg["SPDXID"])?;
        if key == "SPDXRef-Repository" {
            continue;
        }
        let purl = pkg["externalRefs"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| r["referenceType"] == "purl")
            .and_then(|r| r["referenceLocator"].as_str())
            .and_then(|p| p.strip_prefix("pkg:"))
            .and_then(|s| s.split_once('/'));
        let (ecosystem, name) = if let Some((kind, raw)) = purl {
            let raw = raw.split(['?', '#']).next().ok_or(Invalid)?;
            let raw = raw
                .rsplit_once('@')
                .filter(|(n, _)| !n.is_empty())
                .map_or(raw, |(n, _)| n);
            (
                field(&Value::from(kind))?,
                field(&Value::from(raw.replace("%40", "@")))?,
            )
        } else {
            ("unknown".into(), field(&pkg["name"])?)
        };
        let version = field(&pkg["versionInfo"])
            .ok()
            .filter(|s| s != "NOASSERTION" && s != "NONE" && !s.contains(['@', '/', ' ']));
        packages.push(Component {
            key,
            ecosystem,
            name,
            version,
        });
    }
    Ok(Data::Sbom(packages))
}
fn alert(item: &Value) -> Result<Alert> {
    let dependency = &item["dependency"];
    let advisory = &item["security_advisory"];
    let number = item["number"].as_i64().filter(|n| *n > 0).ok_or(Invalid)?;
    let state = field(&item["state"])?;
    if !matches!(
        state.as_str(),
        "open" | "dismissed" | "fixed" | "auto_dismissed"
    ) {
        return Err(Invalid);
    }
    let mut ids = BTreeSet::new();
    for id in [&advisory["ghsa_id"], &advisory["cve_id"]]
        .into_iter()
        .chain(
            advisory["identifiers"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|i| &i["value"]),
        )
        .filter_map(Value::as_str)
    {
        if (id.starts_with("GHSA-") || id.starts_with("CVE-"))
            && id.len() <= 80
            && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            ids.insert(id.to_owned());
        }
    }
    if ids.is_empty() {
        return Err(Invalid);
    }
    Ok(Alert {
        number,
        state,
        ids: ids.into_iter().collect(),
        manifest: field(&dependency["manifest_path"])?,
        ecosystem: field(&dependency["package"]["ecosystem"])?,
        name: field(&dependency["package"]["name"])?,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        github::{Response, parse_response},
        sqlite::SqliteLog,
    };
    use serde_json::json;
    use stacklens_app::github::Repositories;
    use std::cell::RefCell;
    struct Mock(RefCell<Vec<Result<Response>>>);
    impl ReadApi for Mock {
        fn get(&self, repo: &Slug, path: &str) -> Result<Response> {
            assert_eq!(repo.name(), "org/sample");
            assert!(matches!(
                path,
                "/dependency-graph/sbom"
                    | "/dependabot/alerts?per_page=100"
                    | "/dependabot/alerts?per_page=100&after=abc"
            ));
            self.0.borrow_mut().remove(0)
        }
    }
    impl Fetch for Mock {
        fn fetch(&self, repo: &Slug, s: Source) -> Result<Data> {
            fetch(self, repo, s)
        }
    }
    fn page(body: Value, next: Option<&str>) -> Result<Response> {
        Ok(Response {
            body,
            next: next.map(str::to_owned),
        })
    }
    #[test]
    fn selected_spdx_and_paginated_alerts_keep_last_success() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let mut db = SqliteLog::open(&path).unwrap();
        db.enable(&Slug::parse("org/sample").unwrap()).unwrap();
        let item = |n| json!({"number":n,"state":"open","dependency":{"manifest_path":"package-lock.json","package":{"ecosystem":"npm","name":"@org/lib"}},"security_advisory":{"ghsa_id":"GHSA-a","cve_id":"CVE-2026-1001"}});
        let spdx = json!({"sbom":{"name":"org/sample","spdxVersion":"SPDX-2.3","packages":[{"SPDXID":"SPDXRef-Repository"},{"SPDXID":"SPDXRef-id","versionInfo":"1.2.3","externalRefs":[{"referenceType":"purl","referenceLocator":"pkg:npm/%40org/lib@1.2.3"}]}]}});
        let client = Mock(RefCell::new(vec![
            page(spdx, None),
            page(json!([item(1)]), Some("abc")),
            page(json!([item(1), item(2)]), None),
            page(json!([item(3)]), Some("abc")),
            Err(Failure::Permission),
            Err(Failure::Authentication),
            page(json!([]), None),
        ]));
        for (s, t) in [(Source::Sbom, 10), (Source::Alerts, 11)] {
            sync(&mut db, &client, 1, s, t).unwrap()
        }
        assert_eq!(
            sync(&mut db, &client, 1, Source::Alerts, 12),
            Err(Failure::Permission)
        );
        assert_eq!(
            sync(&mut db, &client, 1, Source::Sbom, 13),
            Err(Failure::Authentication)
        );
        drop(db);
        let mut db = SqliteLog::open(&path).unwrap();
        let h = db.history(1, Source::Alerts).unwrap();
        assert_eq!(h.failure, Some(Failure::Permission));
        let Some((11, Data::Alerts(a))) = h.last else {
            panic!()
        };
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].number, 1);
        let Some((10, Data::Sbom(p))) = db.history(1, Source::Sbom).unwrap().last else {
            panic!()
        };
        assert_eq!(p[0].name, "@org/lib");
        assert_eq!(p[0].version.as_deref(), Some("1.2.3"));
        db.disable(1).unwrap();
        assert_eq!(
            sync(&mut db, &client, 1, Source::Alerts, 14),
            Err(Failure::Inactive)
        );
        db.enable(&Slug::parse("org/sample").unwrap()).unwrap();
        sync(&mut db, &client, 1, Source::Alerts, 15).unwrap();
        assert_eq!(
            db.history(1, Source::Alerts).unwrap().last,
            Some((15, Data::Alerts(vec![])))
        );
    }
    #[test]
    fn validates_cursor_and_distinguishes_disabled() {
        assert_eq!(
            next("Link: <https://elsewhere.example/?after=abc>; rel=\"next\"")
                .unwrap()
                .as_deref(),
            Some("abc")
        );
        assert!(next("Link: <https://elsewhere.example/>; rel=\"next\"").is_err());
        assert_eq!(
            parse_response(b"HTTP/2 403\r\n\r\n{\"message\":\"Dependabot alerts are disabled\"}")
                .err(),
            Some(Failure::Disabled)
        );
    }
}
