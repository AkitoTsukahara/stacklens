use super::{SqliteLog, collections};
use crate::feeds::composer::ComposerFeed;
use rusqlite::{Transaction, params};
use stacklens_app::{
    catalog::{Feed, LIMIT},
    collection::Collection,
    history::HistoryError,
    verification::{Checkpoints, Frame},
};
use std::sync::Arc;

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS composer_editions (
 generation INTEGER PRIMARY KEY, payload BLOB NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS composer_points (
 scan INTEGER NOT NULL REFERENCES os_scans(id),
 generation INTEGER NOT NULL REFERENCES composer_editions(generation),
 PRIMARY KEY(scan,generation)
) STRICT;";

/// Seal the outgoing pair inside the writer's transaction. Never synthesize old pairs on GET.
pub(super) fn seal(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT OR IGNORE INTO composer_editions(generation,payload)
        SELECT generation,payload FROM catalogs WHERE id=?1 AND origin=?2 AND generation>0
        AND EXISTS(SELECT 1 FROM os_scans)",
        params![ComposerFeed::ID, ComposerFeed::URL],
    )?;
    tx.execute("INSERT OR IGNORE INTO composer_points(scan,generation)
        SELECT s.id,c.generation FROM catalogs c JOIN os_scans s ON s.id=(SELECT MAX(id) FROM os_scans)
        WHERE c.id=?1 AND c.origin=?2 AND c.generation>0",params![ComposerFeed::ID,ComposerFeed::URL])?;
    Ok(())
}

impl Checkpoints for SqliteLog {
    fn composer_collections(&self, scan: i64) -> Result<Vec<Collection>, HistoryError> {
        collections::load_filtered(&self.0, scan, true).map_err(|_| HistoryError)
    }
    fn previous(&self, scan: i64, generation: Option<i64>) -> Result<Vec<Frame>, HistoryError> {
        let db = &self.0;
        if !db
            .table_exists(None, "composer_points")
            .map_err(|_| HistoryError)?
        {
            return Ok(vec![]);
        }
        let pairs = db
            .prepare(
                "SELECT scan,generation FROM composer_points
            WHERE scan<=?1 AND (?2 IS NULL OR generation<=?2) AND NOT(scan=?1 AND generation IS ?2)
            ORDER BY scan,generation",
            )
            .and_then(|mut stmt| {
                stmt.query_map(params![scan, generation], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(|_| HistoryError)?;
        let mut result = vec![];
        let mut last = None;
        let mut advisories = Arc::new(vec![]);
        for (scan, generation) in pairs {
            if last != Some(generation) {
                let raw: Vec<u8> = db.query_row(
                    "SELECT payload FROM composer_editions WHERE generation=? AND length(payload)<=?",
                    params![generation,LIMIT as i64],
                    |row|row.get(0)
                ).map_err(|_|HistoryError)?;
                advisories = Arc::new(ComposerFeed::decode(&raw).map_err(|_| HistoryError)?);
                last = Some(generation);
            }
            result.push(Frame {
                scan,
                generation,
                collections: self.composer_collections(scan)?,
                advisories: advisories.clone(),
            });
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stacklens_app::{
        Inventory,
        catalog::CatalogStore,
        collection::{Failure, Gap, Observations},
        decision::{Decision, Decisions, Entry, Status, Target, record},
        history::ScanLog,
        report::snapshot,
        verification::{Verdict, review},
    };
    use stacklens_domain::asset::{Asset, Installation};

    const ID: &str = "GHSA-test-1234-0001";

    fn feed(store: &mut SqliteLog, limit: &str) {
        let item = serde_json::json!([{
            "ghsa_id":ID,"withdrawn_at":null,"state":"published","identifiers":[],
            "html_url":format!("https://github.com/composer/composer/security/advisories/{ID}"),
            "vulnerabilities":[{"package":{"ecosystem":"composer","name":"composer/composer"},
                "vulnerable_version_range":format!("<{limit}"),"patched_versions":limit}]
        }]);
        store
            .record(
                ComposerFeed::ID,
                ComposerFeed::URL,
                10,
                Ok(&serde_json::to_vec(&item).unwrap()),
            )
            .unwrap();
    }

    fn scan(store: &mut SqliteLog, brew: Option<&str>, manual: Option<&str>) -> i64 {
        let mut collections = vec![];
        for (source, version) in [("homebrew", brew), ("manual", manual)] {
            let mut observations = Observations::default();
            if let Some(version) = version {
                let (installation, path) = if source == "homebrew" {
                    (
                        Installation::Homebrew {
                            prefix: "/brew".into(),
                            formula: "composer".into(),
                        },
                        format!("/brew/Cellar/composer/{version}/bin/composer"),
                    )
                } else {
                    (Installation::Manual, "/manual".into())
                };
                observations.assets.push(Asset {
                    name: "composer".into(),
                    installation,
                    path,
                    version: Some(version.into()),
                    aliases: vec![],
                    preferred: false,
                    evidence: "fixture".into(),
                });
            } else if source == "homebrew" {
                observations.gaps.push(Gap {
                    path: "/brew/Cellar/composer".into(),
                    reason: Failure::Unreadable,
                });
            }
            collections.push(Collection {
                source: format!("{source}/composer"),
                observations,
            });
        }
        store
            .append("fixture", 10, Inventory::Unsupported, &collections)
            .unwrap()
    }

    fn states(store: &SqliteLog, id: i64) -> Vec<Verdict> {
        let source = snapshot::<ComposerFeed>(Some(store), 20);
        review(store, id, &source)
            .unwrap()
            .iter()
            .map(|case| case.observations.last().unwrap().verdict)
            .collect()
    }

    #[test]
    fn only_an_identifiable_updated_copy_is_verified_and_regressions_keep_decisions() {
        use Verdict::*;
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut log = SqliteLog::open(file.path()).unwrap();
        let old = Some("2.8.0");
        let first = scan(&mut log, old, old);
        feed(&mut log, "2.9.0");
        let target = Target {
            scan: first,
            generation: 1,
            advisory: ID.into(),
            path: "/brew/Cellar/composer/2.8.0/bin/composer".into(),
        };
        let event = Entry {
            target,
            at: 10,
            decision: Decision::new(Status::Done, "reported", None, 10).unwrap(),
        };
        record::<ComposerFeed>(&mut log, event).unwrap();
        assert_eq!(states(&log, first), [Match, Match]);
        let second = scan(&mut log, Some("2.9.0"), old);
        assert_eq!(states(&log, second), [Fixed, Match]);
        drop(log);
        let mut log = SqliteLog::open(file.path()).unwrap();
        let third = scan(&mut log, old, old);
        assert_eq!(states(&log, third), [Returned, Match]);
        assert_eq!(log.decisions().unwrap()[0].decision.status, Status::Done);
        let missing = scan(&mut log, None, None);
        assert_eq!(states(&log, missing), [Unverified, Unverified]);
        let unknown = scan(&mut log, Some("invalid"), Some("unknown"));
        assert_eq!(states(&log, unknown), [Unverified, Unverified]);
    }

    #[test]
    fn changing_the_feed_without_updating_cannot_close_a_finding() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut log = SqliteLog::open(file.path()).unwrap();
        let scan = scan(&mut log, Some("2.8.0"), Some("2.8.0"));
        feed(&mut log, "2.9.0");
        feed(&mut log, "2.7.0");
        assert_eq!(
            states(&log, scan),
            [Verdict::DataChanged, Verdict::DataChanged]
        );
        let rows = review(&log, scan, &snapshot::<ComposerFeed>(Some(&log), 30)).unwrap();
        let points = &rows[0].observations;
        assert_eq!(points[0].generation, Some(1));
        assert_eq!(points[1].generation, Some(2));
        assert_eq!(points[0].scan, points[1].scan);
    }
}
