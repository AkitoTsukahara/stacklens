mod catalog;
mod checkpoints;
mod collections;
mod cooldown;
mod decisions;
mod github;
mod hold;
mod package_decisions;
mod projects;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, params};
use stacklens_app::collection::Collection;
use stacklens_app::history::{Attempt, HistoryError, OsHistory, ScanLog, ScanTime};
use stacklens_app::{Inventory, ReadError};
use stacklens_domain::MacOsRelease;
use std::path::Path;

pub struct SqliteLog(Connection);

impl SqliteLog {
    pub fn open(path: &Path) -> Result<Self, HistoryError> {
        let mut connection = Connection::open(path).map_err(|_| HistoryError)?;
        connection
            .pragma_update(None, "foreign_keys", true)
            .map_err(|_| HistoryError)?;
        let tx = connection.transaction().map_err(|_| HistoryError)?;
        tx.execute_batch(include_str!("os_scans.sql"))
            .map_err(|_| HistoryError)?;
        tx.execute_batch(include_str!("sqlite/collections.sql"))
            .map_err(|_| HistoryError)?;
        tx.execute_batch(hold::SCHEMA).map_err(|_| HistoryError)?;
        tx.execute_batch(cooldown::SCHEMA)
            .map_err(|_| HistoryError)?;
        tx.execute_batch(catalog::SCHEMA)
            .map_err(|_| HistoryError)?;
        tx.execute_batch(checkpoints::SCHEMA)
            .map_err(|_| HistoryError)?;
        tx.execute_batch(github::SCHEMA).map_err(|_| HistoryError)?;
        tx.execute_batch(projects::SCHEMA)
            .map_err(|_| HistoryError)?;
        tx.execute_batch(package_decisions::SCHEMA)
            .map_err(|_| HistoryError)?;
        tx.execute_batch(decisions::SCHEMA)
            .map_err(|_| HistoryError)?;
        tx.commit().map_err(|_| HistoryError)?;
        Ok(Self(connection))
    }

    /// GET must not initialize the database or apply migrations.
    pub fn open_read_only(path: &Path) -> Result<Option<Self>, HistoryError> {
        if !path.try_exists().map_err(|_| HistoryError)? {
            return Ok(None);
        }
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|_| HistoryError)?;
        if !db
            .table_exists(None, "os_scans")
            .map_err(|_| HistoryError)?
        {
            return Ok(None);
        }
        // Keep the inventory, advisory editions and independent repository panels
        // on one snapshot for the lifetime of this read-only request.
        db.execute_batch("BEGIN DEFERRED")
            .map_err(|_| HistoryError)?;
        Ok(Some(Self(db)))
    }

    #[cfg(test)]
    fn read(path: &Path) -> Result<Option<OsHistory>, HistoryError> {
        match Self::open_read_only(path)? {
            Some(log) => log.history(),
            None => Ok(None),
        }
    }
}

fn decode(row: &Row<'_>) -> rusqlite::Result<Attempt<Inventory>> {
    let outcome: String = row.get(3)?;
    let result = match outcome.as_str() {
        "observed" => {
            let version: String = row.get(4)?;
            let build: String = row.get(5)?;
            let os = MacOsRelease::parse(&version, &build).ok_or(rusqlite::Error::InvalidQuery)?;
            Inventory::Observed(os)
        }
        "command_failed" => Inventory::Failed(ReadError::CommandFailed),
        "invalid_output" => Inventory::Failed(ReadError::InvalidOutput),
        "unsupported" => Inventory::Unsupported,
        _ => return Err(rusqlite::Error::InvalidQuery),
    };
    Ok(Attempt {
        id: row.get(0)?,
        source: row.get(1)?,
        unix_seconds: row.get(2)?,
        result,
    })
}

impl ScanLog for SqliteLog {
    fn append(
        &mut self,
        source: &str,
        unix_seconds: i64,
        result: Inventory,
        collections: &[Collection],
    ) -> Result<i64, HistoryError> {
        let (outcome, version, build) = match &result {
            Inventory::Observed(os) => ("observed", Some(os.version()), Some(os.build())),
            Inventory::Unsupported => ("unsupported", None, None),
            Inventory::Failed(ReadError::CommandFailed) => ("command_failed", None, None),
            Inventory::Failed(ReadError::InvalidOutput) => ("invalid_output", None, None),
            Inventory::Failed(ReadError::UnsupportedPlatform) => return Err(HistoryError),
        };
        let tx = self.0.transaction().map_err(|_| HistoryError)?;
        checkpoints::seal(&tx).map_err(|_| HistoryError)?;
        tx.execute(
            "INSERT INTO os_scans (source, unix_seconds, outcome, version, build) VALUES (?, ?, ?, ?, ?)",
            params![source, unix_seconds, outcome, version, build],
        ).map_err(|_| HistoryError)?;
        let id = tx.last_insert_rowid();
        collections::insert(&tx, id, collections).map_err(|_| HistoryError)?;
        tx.commit().map_err(|_| HistoryError)?;
        Ok(id)
    }

    fn outcome(&self, id: i64) -> Result<Option<Inventory>, HistoryError> {
        self.0.query_row("SELECT id, source, unix_seconds, outcome, version, build FROM os_scans WHERE id = ?",[id],decode)
            .optional().map(|a|a.map(|attempt|attempt.result)).map_err(|_|HistoryError)
    }

    fn collections(&self, id: i64) -> Result<Vec<Collection>, HistoryError> {
        collections::load(&self.0, id).map_err(|_| HistoryError)
    }

    fn scans_through(&self, latest: i64) -> Result<Vec<ScanTime>, HistoryError> {
        self.0
            .prepare("SELECT id, unix_seconds FROM os_scans WHERE id <= ? ORDER BY id DESC")
            .and_then(|mut query| {
                query
                    .query_map([latest], |row| {
                        Ok(ScanTime {
                            id: row.get(0)?,
                            unix_seconds: row.get(1)?,
                        })
                    })?
                    .collect()
            })
            .map_err(|_| HistoryError)
    }

    fn history(&self) -> Result<Option<OsHistory>, HistoryError> {
        // One statement gives both IDs a single snapshot, even during another scan.
        let mut stmt = self
            .0
            .prepare(
                "SELECT id, source, unix_seconds, outcome, version, build FROM os_scans
             WHERE id IN ( (SELECT MAX(id) FROM os_scans),
                           (SELECT MAX(id) FROM os_scans WHERE outcome = 'observed') )
             ORDER BY id DESC",
            )
            .map_err(|_| HistoryError)?;
        let mut rows = stmt.query_map([], decode).map_err(|_| HistoryError)?;
        let Some(latest) = rows.next().transpose().map_err(|_| HistoryError)? else {
            return Ok(None);
        };
        let success = if matches!(latest.result, Inventory::Observed(_)) {
            Some(latest.clone())
        } else {
            rows.next().transpose().map_err(|_| HistoryError)?
        };
        let last_success = success
            .map(|a| match a.result {
                Inventory::Observed(os) => Ok(Attempt {
                    id: a.id,
                    source: a.source,
                    unix_seconds: a.unix_seconds,
                    result: os,
                }),
                _ => Err(HistoryError),
            })
            .transpose()?;
        Ok(Some(OsHistory {
            latest,
            last_success,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stacklens_app::history::contract::check_history;

    #[test]
    fn compares_saved_scans() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut log = SqliteLog::open(file.path()).unwrap();
        stacklens_app::history::contract::check_comparison(&mut log);
        stacklens_app::history::contract::check_global_packages(&mut log);
    }

    #[test]
    fn read_only_view_does_not_create_files_or_hide_corruption() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scans.sqlite");
        assert_eq!(SqliteLog::read(&path), Ok(None));
        assert!(!path.exists());
        std::fs::write(&path, b"unreadable database").unwrap();
        assert_eq!(SqliteLog::read(&path), Err(HistoryError));
    }

    #[test]
    fn contract_survives_reopen_and_reapplying_schema() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path();
        assert_eq!(SqliteLog::read(path), Ok(None));
        let mut log = SqliteLog::open(path).unwrap();
        check_history(&mut log);
        stacklens_app::history::contract::check_collections(&mut log);
        for result in [
            Inventory::Unsupported,
            Inventory::Failed(ReadError::CommandFailed),
        ] {
            log.append("fixture", 300, result.clone(), &[]).unwrap();
            drop(log);
            let saved = SqliteLog::read(path).unwrap().unwrap();
            assert_eq!(saved.latest.result, result);
            assert_eq!(
                saved.last_success.as_ref().unwrap().result.version(),
                "15.2"
            );
            log = SqliteLog::open(path).unwrap();
            assert_eq!(log.history().unwrap(), Some(saved));
        }
    }

    #[test]
    fn failure_after_insert_rolls_back_the_entire_attempt() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut log = SqliteLog::open(file.path()).unwrap();
        check_history(&mut log);
        let before = log.history().unwrap();
        log.0
            .execute_batch(
                "CREATE TRIGGER fail AFTER INSERT ON os_scans
            BEGIN SELECT RAISE(FAIL, 'test failure after write'); END;",
            )
            .unwrap();
        assert_eq!(
            log.append("fixture", 400, Inventory::Unsupported, &[]),
            Err(HistoryError)
        );
        drop(log);
        assert_eq!(SqliteLog::read(file.path()).unwrap(), before);
    }
}
