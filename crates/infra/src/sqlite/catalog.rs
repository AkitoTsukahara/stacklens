use super::SqliteLog;
use rusqlite::{OptionalExtension, params};
use stacklens_app::catalog::{CatalogStore, Edition, State, StoreError, SyncError};

pub(super) const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS package_editions (
 source TEXT NOT NULL, generation INTEGER NOT NULL, synced_at INTEGER NOT NULL,origin TEXT NOT NULL,payload BLOB NOT NULL,PRIMARY KEY(source,generation)
) STRICT;
CREATE TABLE IF NOT EXISTS catalogs (
 id TEXT PRIMARY KEY, attempted_at INTEGER NOT NULL,
 error TEXT CHECK (error IN ('transport','too_large','invalid')),
 generation INTEGER NOT NULL DEFAULT 0,
 origin TEXT, synced_at INTEGER, payload BLOB,
 CHECK ((generation = 0 AND error IS NOT NULL AND origin IS NULL AND synced_at IS NULL AND payload IS NULL)
 OR (generation > 0 AND origin IS NOT NULL AND synced_at IS NOT NULL AND payload IS NOT NULL))
) STRICT;
CREATE TABLE IF NOT EXISTS sync_attempts (
 attempt INTEGER PRIMARY KEY, source TEXT NOT NULL, origin TEXT NOT NULL,
 attempted_at INTEGER NOT NULL, generation INTEGER NOT NULL, error TEXT
) STRICT;";

impl CatalogStore for SqliteLog {
    fn record(
        &mut self,
        id: &str,
        origin: &str,
        at: i64,
        result: Result<&[u8], SyncError>,
    ) -> Result<(), StoreError> {
        let tx = self.0.transaction().map_err(|_| StoreError)?;
        if id == "composer" && result.is_ok() {
            super::checkpoints::seal(&tx).map_err(|_| StoreError)?;
        }
        if matches!(id, "packagist" | "npm") && result.is_ok() {
            tx.execute("INSERT INTO package_editions SELECT id,generation,synced_at,origin,payload FROM catalogs WHERE id=? AND generation>0",[id]).map_err(|_|StoreError)?;
        }
        match result {
            Ok(bytes) => tx.execute(
                "INSERT INTO catalogs(id,attempted_at,generation,origin,synced_at,payload)
                VALUES (?1,?2,1,?3,?2,?4) ON CONFLICT(id) DO UPDATE SET attempted_at=?2,
                generation=generation+1, origin=?3,synced_at=?2,payload=?4,error=NULL",
                params![id, at, origin, bytes],
            ),
            Err(error) => {
                let code = match error {
                    SyncError::Transport => "transport",
                    SyncError::TooLarge => "too_large",
                    SyncError::Invalid => "invalid",
                };
                tx.execute(
                    "INSERT INTO catalogs(id,attempted_at,error) VALUES (?1,?2,?3)
                    ON CONFLICT(id) DO UPDATE SET attempted_at=?2,error=?3",
                    params![id, at, code],
                )
            }
        }
        .map_err(|_| StoreError)?;
        tx.execute(
            "INSERT INTO sync_attempts(source,origin,attempted_at,generation,error)
            SELECT id,?2,attempted_at,generation,error FROM catalogs WHERE id=?1",
            params![id, origin],
        )
        .map_err(|_| StoreError)?;
        tx.commit().map_err(|_| StoreError)
    }
    fn read(&self, id: &str) -> Result<State<Vec<u8>>, StoreError> {
        if !self
            .0
            .table_exists(None, "catalogs")
            .map_err(|_| StoreError)?
        {
            return Ok(State::default());
        }
        let sql = "SELECT attempted_at,error,generation,origin,synced_at,payload
                   FROM catalogs WHERE id=?";
        self.0
            .query_row(sql, [id], |row| {
                let error = match row.get::<_, Option<String>>(1)?.as_deref() {
                    None => None,
                    Some("transport") => Some(SyncError::Transport),
                    Some("invalid") => Some(SyncError::Invalid),
                    Some("too_large") => Some(SyncError::TooLarge),
                    _ => return Err(rusqlite::Error::InvalidQuery),
                };
                let generation = row.get(2)?;
                let current = if generation == 0 {
                    None
                } else {
                    Some(Edition {
                        generation,
                        origin: row.get(3)?,
                        synced_at: row.get(4)?,
                        data: row.get(5)?,
                    })
                };
                Ok(State {
                    attempted_at: Some(row.get(0)?),
                    error,
                    current,
                })
            })
            .optional()
            .map(Option::unwrap_or_default)
            .map_err(|_| StoreError)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refresh_survives_reopen_and_failed_storage() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut store = SqliteLog::open(file.path()).unwrap();
        stacklens_app::catalog::contract::exercise(&mut store);
        let saved = store.read("example").unwrap();
        store.0.execute_batch("CREATE TRIGGER refuse BEFORE INSERT ON sync_attempts BEGIN SELECT RAISE(ABORT,'full');END;").unwrap();
        assert_eq!(store.record("example", "new", 6, Ok(&[9])), Err(StoreError));
        drop(store);
        let reopened = SqliteLog::open_read_only(file.path()).unwrap().unwrap();
        assert_eq!(reopened.read("example").unwrap(), saved);
        let count: i64 = reopened
            .0
            .query_row(
                "SELECT count(*) FROM sync_attempts WHERE source='example'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 6);
    }
}
