use super::{HistoryError, OptionalExtension, SqliteLog, params};
use stacklens_app::cooldown::{Cooldown, Settings};

pub const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS update_policy(
    id INTEGER PRIMARY KEY CHECK(id=1), days INTEGER NOT NULL CHECK(days BETWEEN 0 AND 30),
    bypass_security INTEGER NOT NULL CHECK(bypass_security IN (0,1))
);";

impl Settings for SqliteLog {
    fn cooldown(&self) -> Result<Cooldown, HistoryError> {
        if !self
            .0
            .table_exists(None, "update_policy")
            .map_err(|_| HistoryError)?
        {
            return Ok(Cooldown::default());
        }
        let row = self
            .0
            .query_row(
                "SELECT days,bypass_security FROM update_policy WHERE id=1",
                [],
                |r| Ok((r.get::<_, u16>(0)?, r.get::<_, bool>(1)?)),
            )
            .optional()
            .map_err(|_| HistoryError)?;
        match row {
            None => Ok(Cooldown::default()),
            Some((days, bypass)) => Cooldown::from_saved(days, bypass).ok_or(HistoryError),
        }
    }
    fn save_cooldown(&mut self, value: Cooldown) -> Result<(), HistoryError> {
        self.0
            .execute(
                "INSERT INTO update_policy VALUES(1,?,?) ON CONFLICT(id)
        DO UPDATE SET days=excluded.days,bypass_security=excluded.bypass_security",
                params![value.days(), value.bypass_security],
            )
            .map(|_| ())
            .map_err(|_| HistoryError)
    }
}
#[test]
fn previous_limit_is_capped_without_writing_on_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("legacy");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(include_str!("../os_scans.sql")).unwrap();
    db.execute_batch("CREATE TABLE update_policy(id INTEGER PRIMARY KEY, days INTEGER CHECK(days BETWEEN 0 AND 365), bypass_security INTEGER);
        INSERT INTO update_policy VALUES(1, 31, 0);").unwrap();
    let current = SqliteLog::open_read_only(&path)
        .unwrap()
        .unwrap()
        .cooldown()
        .unwrap();
    assert_eq!(current, Cooldown::new(30, false).unwrap());
    let stored = || {
        db.query_row("SELECT days FROM update_policy", [], |r| r.get::<_, u16>(0))
            .unwrap()
    };
    assert_eq!(stored(), 31);
    SqliteLog::open(&path)
        .unwrap()
        .save_cooldown(current)
        .unwrap();
    assert_eq!(stored(), 30);
}

#[test]
fn old_databases_are_readable_without_migration() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(include_str!("../os_scans.sql"))
        .unwrap();
    let read = || {
        SqliteLog::open_read_only(&path)
            .unwrap()
            .unwrap()
            .cooldown()
            .unwrap()
    };
    assert_eq!(read(), Cooldown::default());
    let value = Cooldown::new(13, false).unwrap();
    SqliteLog::open(&path)
        .unwrap()
        .save_cooldown(value)
        .unwrap();
    assert_eq!(read(), value);
}
