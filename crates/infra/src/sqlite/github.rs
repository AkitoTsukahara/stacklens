use super::SqliteLog;
use stacklens_app::github::*;
pub const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS registry_consent(id INTEGER PRIMARY KEY CHECK(id=1));
CREATE TABLE IF NOT EXISTS repositories(id INTEGER PRIMARY KEY,slug TEXT UNIQUE NOT NULL,active INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS removed_repositories(repo INTEGER PRIMARY KEY REFERENCES repositories);
CREATE TABLE IF NOT EXISTS github_history(
 id INTEGER PRIMARY KEY, repo INTEGER NOT NULL REFERENCES repositories, source TEXT NOT NULL, at INTEGER NOT NULL,
 failure TEXT, payload TEXT,CHECK((failure IS NULL)!=(payload IS NULL)));
CREATE INDEX IF NOT EXISTS github_attempts ON github_history(repo,source,id);";
impl Selection for SqliteLog {
    fn enable_all(&mut self, slugs: &[Slug]) -> Result<()> {
        let tx = self.0.transaction().map_err(|_| Failure::Storage)?;
        for slug in slugs {
            tx.execute("INSERT INTO repositories(slug,active) VALUES(?,1) ON CONFLICT(slug) DO UPDATE SET active=1",[slug.name()]).map_err(|_|Failure::Storage)?;
            tx.execute(
                "DELETE FROM removed_repositories WHERE repo=(SELECT id FROM repositories WHERE slug=?)",
                [slug.name()],
            ).map_err(|_|Failure::Storage)?;
        }
        tx.commit().map_err(|_| Failure::Storage)
    }
}
impl Repositories for SqliteLog {
    fn repositories(&self) -> Result<Vec<Repository>> {
        if !self
            .0
            .table_exists(None, "repositories")
            .map_err(|_| Failure::Storage)?
        {
            return Ok(vec![]);
        }
        let sql = if self
            .0
            .table_exists(None, "removed_repositories")
            .map_err(|_| Failure::Storage)?
        {
            "SELECT id,slug,active FROM repositories WHERE id NOT IN (SELECT repo FROM removed_repositories) ORDER BY id"
        } else {
            "SELECT id,slug,active FROM repositories ORDER BY id"
        };
        self.0
            .prepare(sql)
            .and_then(|mut s| {
                s.query_map([], |row| {
                    let name: String = row.get(1)?;
                    Ok(Repository {
                        id: row.get(0)?,
                        slug: Slug::parse(&name).ok_or(rusqlite::Error::InvalidQuery)?,
                        active: row.get(2)?,
                    })
                })?
                .collect()
            })
            .map_err(|_| Failure::Storage)
    }
    fn enable(&mut self, slug: &Slug) -> Result<()> {
        self.enable_all(std::slice::from_ref(slug))
    }
    fn disable(&mut self, id: i64) -> Result<()> {
        deactivate(&self.0, id)
    }
    fn remove_from_list(&mut self, id: i64) -> Result<()> {
        let tx = self.0.transaction().map_err(|_| Failure::Storage)?;
        deactivate(&tx, id)?;
        tx.execute("INSERT INTO removed_repositories(repo) VALUES(?)", [id])
            .map_err(|_| Failure::Storage)?;
        tx.commit().map_err(|_| Failure::Storage)
    }
}

fn deactivate(db: &rusqlite::Connection, id: i64) -> Result<()> {
    match db.execute(
        "UPDATE repositories SET active=0 WHERE id=? AND id NOT IN (SELECT repo FROM removed_repositories)",
        [id],
    ).map_err(|_| Failure::Storage)? {
        1 => Ok(()),
        _ => Err(Failure::Inactive),
    }
}

use data::*;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
fn serialize(data: &Data) -> String {
    let rows: Vec<Value> = match data {
        Data::Sbom(items) => items
            .iter()
            .map(|p| json!([p.key, p.ecosystem, p.name, p.version]))
            .collect(),
        Data::Issues(items) => items
            .iter()
            .map(|i| json!([i.number, i.title, i.created_at, i.is_new]))
            .collect(),
        Data::Alerts(items) => items
            .iter()
            .map(|a| {
                json!([
                    a.number,
                    a.manifest,
                    a.ecosystem,
                    a.name,
                    a.ids,
                    a.state,
                    a.first_patched
                ])
            })
            .collect(),
    };
    Value::Array(rows).to_string()
}
fn deserialize(source: Source, raw: &str) -> Result<Data> {
    type PackageRow = (String, String, String, Option<String>);
    type AlertRow = (
        i64,
        String,
        String,
        String,
        Vec<String>,
        String,
        Option<String>,
    );
    Ok(match source {
        Source::Sbom => Data::Sbom(
            serde_json::from_str::<Vec<PackageRow>>(raw)
                .map_err(|_| Failure::Storage)?
                .into_iter()
                .map(|(key, ecosystem, name, version)| Component {
                    key,
                    ecosystem,
                    name,
                    version,
                })
                .collect(),
        ),
        Source::Issues => Data::Issues(
            serde_json::from_str::<Vec<(i64, String, i64, bool)>>(raw)
                .map_err(|_| Failure::Storage)?
                .into_iter()
                .map(|(number, title, created_at, is_new)| Issue {
                    number,
                    title,
                    created_at,
                    is_new,
                })
                .collect(),
        ),
        Source::Alerts => Data::Alerts(
            serde_json::from_str::<Vec<Vec<Value>>>(raw)
                .map_err(|_| Failure::Storage)?
                .into_iter()
                .map(|mut row| {
                    // Snapshots saved before the first patched version was recorded.
                    if row.len() == 6 {
                        row.push(Value::Null);
                    }
                    serde_json::from_value::<AlertRow>(Value::Array(row))
                        .map_err(|_| Failure::Storage)
                })
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .map(
                    |(number, manifest, ecosystem, name, ids, state, first_patched)| Alert {
                        first_patched,
                        number,
                        manifest,
                        ecosystem,
                        name,
                        ids,
                        state,
                    },
                )
                .collect(),
        ),
    })
}
fn code(error: Failure) -> &'static str {
    match error {
        Failure::Authentication => "auth",
        Failure::Permission => "permission",
        Failure::Disabled => "disabled",
        Failure::Unavailable => "unavailable",
        Failure::Limit => "limit",
        Failure::Invalid => "invalid",
        Failure::Transport => "transport",
        Failure::Pending => "pending",
        Failure::Expired => "expired",
        Failure::Inactive => "inactive",
        Failure::Storage => "storage",
    }
}
fn failure(s: &str) -> Failure {
    [
        Failure::Authentication,
        Failure::Permission,
        Failure::Disabled,
        Failure::Unavailable,
        Failure::Limit,
        Failure::Invalid,
        Failure::Transport,
        Failure::Pending,
        Failure::Expired,
        Failure::Inactive,
    ]
    .into_iter()
    .find(|e| code(*e) == s)
    .unwrap_or(Failure::Storage)
}
impl HistoryStore for SqliteLog {
    fn record(&mut self, id: i64, source: Source, at: i64, response: &Result<Data>) -> Result<()> {
        let (failure, payload) = match response {
            Ok(d) => (None, Some(serialize(d))),
            Err(e) => (Some(code(*e)), None),
        };
        let count = self
            .0
            .execute(
                "INSERT INTO github_history(repo,source,at,failure,payload)
 SELECT id,?,?,?,? FROM repositories WHERE id=? AND active=1",
                params![source.key(), at, failure, payload, id],
            )
            .map_err(|_| Failure::Storage)?;
        if count == 1 {
            Ok(())
        } else {
            Err(Failure::Inactive)
        }
    }
    fn history(&self, id: i64, source: Source) -> Result<History> {
        if !self
            .0
            .table_exists(None, "github_history")
            .map_err(|_| Failure::Storage)?
        {
            return Ok(History::default());
        }
        let row=self.0.query_row("SELECT attempt.at,attempt.failure,success.at,success.payload FROM github_history attempt
 LEFT JOIN github_history success ON success.id=(SELECT MAX(id) FROM github_history WHERE repo=?1 AND source=?2 AND failure IS NULL)
 WHERE attempt.repo=?1 AND attempt.source=?2 ORDER BY attempt.id DESC LIMIT 1",params![id,source.key()],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,Option<String>>(1)?,r.get::<_,Option<i64>>(2)?,r.get::<_,Option<String>>(3)?))).optional().map_err(|_|Failure::Storage)?;
        let Some((at, error, success, data)) = row else {
            return Ok(History::default());
        };
        let last = match success.zip(data) {
            Some((at, raw)) => Some((at, deserialize(source, &raw)?)),
            None => None,
        };
        Ok(History {
            attempted: Some(at),
            failure: error.as_deref().map(failure),
            last,
        })
    }
}

impl registry::Permission for SqliteLog {
    fn registry_allowed(&self) -> Result<bool> {
        if !self
            .0
            .table_exists(None, "registry_consent")
            .map_err(|_| Failure::Storage)?
        {
            return Ok(false);
        }
        self.0
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM registry_consent WHERE id=1)",
                [],
                |r| r.get(0),
            )
            .map_err(|_| Failure::Storage)
    }
    fn allow_registry(&mut self, allowed: bool) -> Result<()> {
        let sql = if allowed {
            "INSERT OR IGNORE INTO registry_consent(id) VALUES(1)"
        } else {
            "DELETE FROM registry_consent"
        };
        self.0
            .execute(sql, [])
            .map(|_| ())
            .map_err(|_| Failure::Storage)
    }
}

#[cfg(test)]
mod registry_tests {
    use super::*;
    use registry::{Package, Permission, Releases, lookup};
    use std::cell::Cell;

    struct Fake(Cell<usize>);
    impl Releases for Fake {
        fn versions(&self, package: &Package<'_>) -> Result<Vec<String>> {
            self.0.set(self.0.get() + 1);
            assert_eq!(package.name(), "demo-lib");
            Ok(vec!["2.0.0".to_owned()])
        }
    }
    #[test]
    fn lookup_only_for_allowed_active_and_observed_dependency() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let mut db = SqliteLog::open(&path).unwrap();
        db.enable(&Slug::parse("example/shop").unwrap()).unwrap();
        let packages = Data::Sbom(vec![Component {
            key: "id".into(),
            ecosystem: "npm".into(),
            name: "demo-lib".into(),
            version: Some("1.0.0".into()),
        }]);
        db.record(1, Source::Sbom, 1, &Ok(packages)).unwrap();
        let remote = Fake(Cell::new(0));
        let check = |name: &str| {
            lookup(
                SqliteLog::open_read_only(&path).unwrap().unwrap(),
                &remote,
                1,
                Package::parse("npm", name).unwrap(),
                &["1.0.0".into()],
            )
        };
        assert!(check("demo-lib").is_err());
        db.allow_registry(true).unwrap();
        assert!(check("not-in-sbom").is_err());
        assert_eq!(
            check("demo-lib").unwrap().comparisons,
            [Some(std::cmp::Ordering::Less)]
        );
        db.disable(1).unwrap();
        assert!(check("demo-lib").is_err());
        db.enable(&Slug::parse("example/shop").unwrap()).unwrap();
        db.record(1, Source::Sbom, 2, &Err(Failure::Permission))
            .unwrap();
        assert!(check("demo-lib").is_err());
        db.allow_registry(false).unwrap();
        assert!(!db.registry_allowed().unwrap());
        assert_eq!(remote.0.get(), 1);
    }
}
