use rusqlite::{Connection, Error, Result, Transaction, params};
use stacklens_app::collection::{Collection, Failure, Gap, Observations};
use stacklens_domain::asset::{Asset, Installation, Manager};

pub(super) fn insert(tx: &Transaction<'_>, scan: i64, collections: &[Collection]) -> Result<()> {
    let mut asset_row = tx.prepare(
        "INSERT INTO assets (collection_id, name, path, version, evidence, installation, prefix, formula)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )?;
    let mut alias_row = tx.prepare("INSERT INTO asset_aliases (asset_id, path) VALUES (?, ?)")?;
    for collection in collections {
        tx.execute(
            "INSERT INTO collections (scan_id, source) VALUES (?, ?)",
            params![scan, collection.source],
        )?;
        let id = tx.last_insert_rowid();
        for asset in &collection.observations.assets {
            if !asset.is_complete() {
                return Err(Error::InvalidQuery);
            }
            let (kind, prefix, formula) = match &asset.installation {
                Installation::Homebrew { prefix, formula } => {
                    ("homebrew", Some(prefix), Some(formula))
                }
                Installation::Manual => ("manual", None, None),
                Installation::Global {
                    manager,
                    environment,
                } => {
                    let kind = match manager {
                        Manager::Composer => "composer",
                        Manager::Npm => "npm",
                    };
                    tx.execute("INSERT INTO global_packages (collection_id, manager, environment, name, version, path, evidence) VALUES (?, ?, ?, ?, ?, ?, ?)",params![id,kind,environment,asset.name,asset.version,asset.path,asset.evidence])?;
                    continue;
                }
            };
            let asset_id = asset_row.insert(params![
                id,
                asset.name,
                asset.path,
                asset.version,
                asset.evidence,
                kind,
                prefix,
                formula
            ])?;
            if asset.preferred {
                tx.execute("INSERT INTO path_choices (asset_id) VALUES (?)", [asset_id])?;
            }
            for alias in &asset.aliases {
                alias_row.execute(params![asset_id, alias])?;
            }
        }
        for path in &collection.observations.checked_environments {
            tx.execute(
                "INSERT INTO checked_environments (collection_id, path) VALUES (?, ?)",
                params![id, path],
            )?;
        }
        for path in &collection.observations.absent {
            tx.execute(
                "INSERT INTO absent_paths (collection_id, path) VALUES (?, ?)",
                params![id, path],
            )?;
        }
        for gap in &collection.observations.gaps {
            let reason = match gap.reason {
                Failure::Unreadable => "unreadable",
                Failure::InvalidMetadata => "invalid_metadata",
                Failure::BrokenLink => "broken_link",
                Failure::UnsupportedFormat => "unsupported_format",
                Failure::LimitExceeded => "limit_exceeded",
            };
            tx.execute(
                "INSERT INTO collection_gaps (collection_id, path, reason) VALUES (?, ?, ?)",
                params![id, gap.path, reason],
            )?;
        }
    }
    Ok(())
}

pub(super) fn load(db: &Connection, scan: i64) -> Result<Vec<Collection>> {
    load_filtered(db, scan, false)
}

pub(super) fn load_filtered(
    db: &Connection,
    scan: i64,
    composer_only: bool,
) -> Result<Vec<Collection>> {
    // Dashboard reads already hold a snapshot across all panels.
    let _guard = db
        .is_autocommit()
        .then(|| db.unchecked_transaction())
        .transpose()?;
    let tx = db;
    // A previous OS-only scan has no collections. An unknown ID is a lookup failure.
    tx.query_row("SELECT 1 FROM os_scans WHERE id = ?", [scan], |_| Ok(()))?;
    if !tx.table_exists(None, "collections")? {
        return Ok(vec![]);
    }
    let mut sources =
        tx.prepare("SELECT id, source FROM collections WHERE scan_id = ? AND (?=0 OR source IN ('manual/composer','homebrew/composer')) ORDER BY id")?;
    sources
        .query_map(params![scan, composer_only], |row| {
            let id = row.get(0)?;
            Ok(Collection {
                source: row.get(1)?,
                observations: Observations {
                    assets: assets(tx, id)?,
                    gaps: gaps(tx, id)?,
                    checked_environments: if tx.table_exists(None, "checked_environments")? {
                        tx.prepare("SELECT path FROM checked_environments WHERE collection_id = ?")?
                            .query_map([id], |row| row.get::<_, String>(0))?
                            .collect::<Result<_>>()?
                    } else {
                        Default::default()
                    },
                    absent: if tx.table_exists(None, "absent_paths")? {
                        tx.prepare("SELECT path FROM absent_paths WHERE collection_id = ?")?
                            .query_map([id], |row| row.get::<_, String>(0))?
                            .collect::<Result<_>>()?
                    } else {
                        Default::default()
                    },
                },
            })
        })?
        .collect()
}

fn assets(db: &Connection, collection: i64) -> Result<Vec<Asset>> {
    let mut query = db.prepare(
        "SELECT a.id, a.name, a.path, a.version, a.evidence, a.installation, a.prefix, a.formula, l.path
         FROM assets a LEFT JOIN asset_aliases l ON a.id = l.asset_id
         WHERE a.collection_id = ? ORDER BY a.id, l.id"
    )?;
    // Older snapshots predate PATH collection.
    let choices = if db.table_exists(None, "path_choices")? {
        db.prepare("SELECT a.id FROM path_choices p JOIN assets a ON p.asset_id = a.id WHERE a.collection_id = ?")?
          .query_map([collection], |row| row.get::<_, i64>(0))?.collect::<Result<std::collections::HashSet<_>>>()?
    } else {
        Default::default()
    };
    let mut rows = query.query([collection])?;
    let mut assets = Vec::new();
    let mut previous = None;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        if previous != Some(id) {
            let installation = match row.get::<_, String>(5)?.as_str() {
                "homebrew" => Installation::Homebrew {
                    prefix: row.get(6)?,
                    formula: row.get(7)?,
                },
                "manual" => Installation::Manual,
                _ => return Err(Error::InvalidQuery),
            };
            assets.push(Asset {
                name: row.get(1)?,
                path: row.get(2)?,
                version: row.get(3)?,
                evidence: row.get(4)?,
                installation,
                preferred: choices.contains(&id),
                aliases: Vec::new(),
            });
            previous = Some(id);
        }
        if let Some(alias) = row.get::<_, Option<String>>(8)? {
            assets
                .last_mut()
                .ok_or(Error::InvalidQuery)?
                .aliases
                .push(alias);
        }
    }
    if db.table_exists(None, "global_packages")? {
        let mut query=db.prepare("SELECT manager, environment, name, version, path, evidence FROM global_packages WHERE collection_id = ? ORDER BY id")?;
        let mut rows = query.query([collection])?;
        while let Some(row) = rows.next()? {
            let manager = match row.get::<_, String>(0)?.as_str() {
                "composer" => Manager::Composer,
                "npm" => Manager::Npm,
                _ => return Err(Error::InvalidQuery),
            };
            assets.push(Asset {
                installation: Installation::Global {
                    manager,
                    environment: row.get(1)?,
                },
                name: row.get(2)?,
                version: row.get(3)?,
                path: row.get(4)?,
                evidence: row.get(5)?,
                preferred: false,
                aliases: vec![],
            });
        }
    }
    if !assets.iter().all(Asset::is_complete) {
        return Err(Error::InvalidQuery);
    }
    Ok(assets)
}

fn gaps(db: &Connection, collection: i64) -> Result<Vec<Gap>> {
    let mut query =
        db.prepare("SELECT path, reason FROM collection_gaps WHERE collection_id = ? ORDER BY id")?;
    query
        .query_map([collection], |row| {
            let reason = match row.get::<_, String>(1)?.as_str() {
                "unreadable" => Failure::Unreadable,
                "invalid_metadata" => Failure::InvalidMetadata,
                "broken_link" => Failure::BrokenLink,
                "unsupported_format" => Failure::UnsupportedFormat,
                "limit_exceeded" => Failure::LimitExceeded,
                _ => return Err(Error::InvalidQuery),
            };
            Ok(Gap {
                path: row.get(0)?,
                reason,
            })
        })?
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sqlite::SqliteLog;
    use stacklens_app::Inventory;
    use stacklens_app::history::{HistoryError, ScanLog};

    #[test]
    fn adds_tables_to_os_only_history_and_rolls_back_partial_collections() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let old = Connection::open(file.path()).unwrap();
        old.execute_batch(include_str!("../os_scans.sql")).unwrap();
        old.execute(
            "INSERT INTO os_scans (source, unix_seconds, outcome, version, build)
            VALUES ('fixture', 100, 'observed', '15.1', '24B83')",
            [],
        )
        .unwrap();
        drop(old);
        let mut log = SqliteLog::open(file.path()).unwrap();
        let before = log.history().unwrap().unwrap();
        assert_eq!(
            before.last_success.as_ref().unwrap().result.build(),
            "24B83"
        );
        assert!(log.collections(before.latest.id).unwrap().is_empty());

        let complete = Collection {
            source: "checked".into(),
            observations: Observations::default(),
        };
        let partial = Collection {
            source: "partial".into(),
            observations: Observations {
                checked_environments: Default::default(),
                absent: Default::default(),
                assets: vec![],
                gaps: vec![Gap {
                    path: "/denied".into(),
                    reason: Failure::Unreadable,
                }],
            },
        };
        log.0
            .execute_batch(
                "CREATE TRIGGER fail AFTER INSERT ON collection_gaps
            BEGIN SELECT RAISE(FAIL, 'simulate disk failure'); END;",
            )
            .unwrap();
        assert_eq!(
            log.append(
                "fixture",
                200,
                Inventory::Unsupported,
                &[complete.clone(), partial]
            ),
            Err(HistoryError)
        );
        drop(log);
        let mut reopened = SqliteLog::open(file.path()).unwrap();
        assert_eq!(reopened.history().unwrap(), Some(before));
        let count: i64 = reopened
            .0
            .query_row("SELECT COUNT(*) FROM collections", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
        let id = reopened
            .append(
                "fixture",
                201,
                Inventory::Unsupported,
                std::slice::from_ref(&complete),
            )
            .unwrap();
        drop(reopened);
        assert_eq!(
            SqliteLog::open(file.path())
                .unwrap()
                .collections(id)
                .unwrap(),
            [complete]
        );
    }
}
