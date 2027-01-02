use super::{GitHub, Next, ReadApi};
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
        Source::Issues => issues(api, repo),
        Source::Sbom => sbom(repo, &api.report(repo)?),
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
                let Next::After(cursor) = cursor else {
                    return Err(Invalid);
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
fn issues(api: &impl ReadApi, repo: &Slug) -> Result<Data> {
    let mut items = BTreeMap::new();
    for page in 1..=100 {
        let path =
            format!("/issues?state=open&sort=created&direction=desc&per_page=100&page={page}");
        let response = api.get(repo, &path)?;
        for row in response
            .body
            .as_array()
            .filter(|a| a.len() <= 100)
            .ok_or(Invalid)?
        {
            // GitHub's issues endpoint also returns pull requests.
            if row.get("pull_request").is_some() {
                continue;
            }
            let number = row["number"].as_i64().filter(|n| *n > 0).ok_or(Invalid)?;
            let title = row["title"]
                .as_str()
                .filter(|t| !t.trim().is_empty() && t.len() <= 4096)
                .ok_or(Invalid)?;
            if row["state"] != "open" {
                return Err(Invalid);
            }
            let created_at = timestamp(row["created_at"].as_str().ok_or(Invalid)?)?;
            items.entry(number).or_insert_with(|| Issue {
                number,
                title: title.into(),
                created_at,
                is_new: false,
            });
        }
        match response.next {
            None => {
                let mut issues: Vec<_> = items.into_values().collect();
                issues.sort_by_key(|i| std::cmp::Reverse((i.created_at, i.number)));
                return Ok(Data::Issues(issues));
            }
            Some(Next::Page(n)) if n == page + 1 => (),
            _ => return Err(Invalid),
        }
    }
    Err(Failure::Limit)
}

// GitHub REST timestamps have UTC seconds precision.
fn timestamp(raw: &str) -> Result<i64> {
    let (date, time) = raw.split_once('T').ok_or(Invalid)?;
    let day = stacklens_domain::support::Date::parse(date).ok_or(Invalid)?;
    let mut parts = time.strip_suffix('Z').ok_or(Invalid)?.split(':');
    let mut part = |max| {
        parts
            .next()
            .filter(|s| s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|s| s.parse::<i64>().ok())
            .filter(|n| *n < max)
            .ok_or(Invalid)
    };
    let seconds = part(24)? * 3600 + part(60)? * 60 + part(60)?;
    if parts.next().is_some() {
        return Err(Invalid);
    }
    Ok(day.midnight_utc() + seconds)
}

// Only copy a page number or opaque cursor, never follow server-provided URLs.
pub(super) fn next(headers: &str) -> Result<Option<Next>> {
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
            if let Some(number) = query.split('&').find_map(|s| s.strip_prefix("page=")) {
                return Ok(Some(Next::Page(number.parse().map_err(|_| Invalid)?)));
            }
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
            return Ok(Some(Next::After(cursor.to_owned())));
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
    // Compare the entire owner/name. GitHub prefixes current SPDX document
    // names with com.github. Older exports use the unprefixed slug.
    let name = doc["name"].as_str().ok_or(Invalid)?;
    if !(name.eq_ignore_ascii_case(repo.name())
        || name
            .strip_prefix("com.github.")
            .is_some_and(|n| n.eq_ignore_ascii_case(repo.name())))
        || !doc["spdxVersion"]
            .as_str()
            .is_some_and(|v| v.starts_with("SPDX-2."))
    {
        return Err(Invalid);
    }
    // Modern exports give the repository a generated SPDXID. Match only
    // the described repository, never a dependency with a similar prefix.
    let described: BTreeSet<_> = doc["relationships"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| {
            r["relationshipType"] == "DESCRIBES" && r["spdxElementId"] == "SPDXRef-DOCUMENT"
        })
        .filter_map(|r| r["relatedSpdxElement"].as_str())
        .collect();
    let mut packages = vec![];
    for pkg in doc["packages"]
        .as_array()
        .filter(|a| a.len() <= 50000)
        .ok_or(Invalid)?
    {
        let key = field(&pkg["SPDXID"])?;
        if key == "SPDXRef-Repository" || (described.contains(key.as_str()) && pkg["name"] == name)
        {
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
        first_patched: field(
            &item["security_vulnerability"]["first_patched_version"]["identifier"],
        )
        .ok(),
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
        fn report(&self, repo: &Slug) -> Result<Value> {
            assert_eq!(repo.name(), "org/sample");
            Ok(self.0.borrow_mut().remove(0)?.body)
        }
        fn get(&self, repo: &Slug, path: &str) -> Result<Response> {
            assert_eq!(repo.name(), "org/sample");
            assert!(matches!(
                path,
                "/issues?state=open&sort=created&direction=desc&per_page=100&page=1"
                    | "/issues?state=open&sort=created&direction=desc&per_page=100&page=2"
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
            next: next.map(|s| Next::After(s.to_owned())),
        })
    }
    #[test]
    fn current_spdx_matches_the_exact_repo_and_excludes_only_the_described_root() {
        let repo = Slug::parse("org/sample").unwrap();
        let mut doc = json!({
            "name": "com.github.Org/Sample", "spdxVersion":"SPDX-2.3",
            "relationships":[{"spdxElementId":"SPDXRef-DOCUMENT","relationshipType":"DESCRIBES","relatedSpdxElement":"SPDXRef-github-org-sample-main-abc123"}],
            "packages":[
                {"SPDXID":"SPDXRef-github-org-sample-main-abc123","name":"com.github.Org/Sample","versionInfo":"main"},
                {"SPDXID":"SPDXRef-github-org-sample-utils","name":"org/sample-utils","versionInfo":"1.2.3",
                 "externalRefs":[{"referenceType":"purl","referenceLocator":"pkg:github/org/sample-utils@1.2.3"}]}
            ]
        });
        let Data::Sbom(items) = sbom(&repo, &doc).unwrap() else {
            panic!()
        };
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "org/sample-utils");
        doc["packages"].as_array_mut().unwrap().pop();
        assert_eq!(sbom(&repo, &doc), Ok(Data::Sbom(vec![])));
        for invalid in [
            "com.github.org/sample-other",
            "com.github.other/sample",
            "xcom.github.org/sample",
        ] {
            doc["name"] = json!(invalid);
            assert_eq!(sbom(&repo, &doc), Err(Invalid));
        }
    }

    #[test]
    fn selected_spdx_and_paginated_alerts_keep_last_success() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let mut db = SqliteLog::open(&path).unwrap();
        db.enable(&Slug::parse("org/sample").unwrap()).unwrap();
        let item = |n| json!({"number":n,"state":"open","security_vulnerability":{"first_patched_version":{"identifier":"2.0.1"}},"dependency":{"manifest_path":"package-lock.json","package":{"ecosystem":"npm","name":"@org/lib"}},"security_advisory":{"ghsa_id":"GHSA-a","cve_id":"CVE-2026-1001"}});
        let spdx = json!({"sbom":{"name":"org/sample","spdxVersion":"SPDX-2.3","packages":[{"SPDXID":"SPDXRef-Repository"},{"SPDXID":"SPDXRef-id","versionInfo":"1.2.3","externalRefs":[{"referenceType":"purl","referenceLocator":"pkg:npm/%40org/lib@1.2.3"}]}]}});
        let client = Mock(RefCell::new(vec![
            page(spdx["sbom"].clone(), None),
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
        assert_eq!(a[0].first_patched.as_deref(), Some("2.0.1"));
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
    fn open_issues_keep_only_display_fields_and_retain_previous_success_on_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let mut db = SqliteLog::open(&path).unwrap();
        db.enable(&Slug::parse("org/sample").unwrap()).unwrap();
        let issue = |n, date| {
            json!({"number":n,"title":"注文の確認 <例>","state":"open","created_at":date,
            "body":"omit-body","user":{"login":"omit-author"}})
        };
        let older = issue(3, "1970-01-01T00:01:00Z");
        let newer = issue(6, "1970-01-01T00:02:00Z");
        let page_two = |body| {
            Ok(Response {
                body,
                next: next(
                    r#"Link: <https://elsewhere.example/?page=2&per_page=100>; rel="next""#,
                )?,
            })
        };
        let client = Mock(RefCell::new(vec![
            page(json!([older]), None),
            page_two(json!([newer,{"pull_request":{},"number":5}])),
            page(json!([newer, older]), None),
            page_two(json!([])),
            Err(Failure::Permission),
            page(json!([{"number":7}]), None),
            page(json!([]), None),
        ]));
        let run = |db: &mut SqliteLog, at| sync(db, &client, 1, Source::Issues, at);
        run(&mut db, 100).unwrap();
        let Some((100, Data::Issues(first))) = db.history(1, Source::Issues).unwrap().last else {
            panic!()
        };
        assert!(!first[0].is_new);
        run(&mut db, 130).unwrap();
        assert_eq!(run(&mut db, 140), Err(Failure::Permission));
        assert_eq!(run(&mut db, 150), Err(Invalid));
        drop(db);
        assert!(
            !std::fs::read(&path)
                .unwrap()
                .windows(5)
                .any(|b| b == b"omit-")
        );
        let mut db = SqliteLog::open(&path).unwrap();
        let history = db.history(1, Source::Issues).unwrap();
        assert_eq!(history.failure, Some(Invalid));
        let Some((130, Data::Issues(rows))) = history.last else {
            panic!()
        };
        assert_eq!(
            rows.iter()
                .map(|i| (i.number, i.is_new))
                .collect::<Vec<_>>(),
            [(6, true), (3, false)]
        );
        assert_eq!(rows[0].title, "注文の確認 <例>");
        db.disable(1).unwrap();
        assert_eq!(run(&mut db, 160), Err(Failure::Inactive));
        db.enable(&Slug::parse("org/sample").unwrap()).unwrap();
        run(&mut db, 170).unwrap();
        assert_eq!(
            db.history(1, Source::Issues).unwrap().last,
            Some((170, Data::Issues(vec![])))
        );
    }

    #[test]
    fn issue_pages_and_creation_dates_are_bounded() {
        assert_eq!(timestamp("1970-01-02T01:02:03Z"), Ok(90123));
        for date in ["2026-02-29T10:00:00Z", "2026-03-12T24:00:00Z", "invalid"] {
            assert_eq!(timestamp(date), Err(Invalid));
        }
        let repo = Slug::parse("org/sample").unwrap();
        for next in [Next::Page(1), Next::Page(3), Next::After("abc".into())] {
            let mock = Mock(RefCell::new(vec![Ok(Response {
                body: json!([]),
                next: Some(next),
            })]));
            assert_eq!(fetch(&mock, &repo, Source::Issues), Err(Invalid));
        }
    }

    #[test]
    fn validates_cursor_and_distinguishes_disabled() {
        assert_eq!(
            next("Link: <https://elsewhere.example/?after=abc>; rel=\"next\"").unwrap(),
            Some(Next::After("abc".into()))
        );
        assert!(next("Link: <https://elsewhere.example/>; rel=\"next\"").is_err());
        assert_eq!(
            parse_response(b"HTTP/2 403\r\n\r\n{\"message\":\"Dependabot alerts are disabled\"}")
                .err(),
            Some(Failure::Disabled)
        );
    }
}
