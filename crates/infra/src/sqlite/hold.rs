use super::SqliteLog;
use rusqlite::{TransactionBehavior, params};
use stacklens_app::{
    decision::{Decision, Error, Status},
    hold::{Store, Update},
};

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS update_holds (
    source TEXT NOT NULL, path TEXT NOT NULL, name TEXT NOT NULL, installed TEXT NOT NULL,
    security INTEGER NOT NULL CHECK(security IN (0,1)),
    reason TEXT NOT NULL, review TEXT NOT NULL, recorded_at INTEGER NOT NULL,
    PRIMARY KEY(source,path,name,installed,security)
) STRICT;";

impl Store for SqliteLog {
    fn update_holds(&self) -> Result<Vec<(Update, Decision)>, Error> {
        if !self
            .0
            .table_exists(None, "update_holds")
            .map_err(|_| Error::Storage)?
        {
            return Ok(vec![]);
        }
        let mut stmt=self.0.prepare("SELECT source,path,name,installed,security,reason,review,recorded_at FROM update_holds").map_err(|_|Error::Storage)?;
        stmt.query_map([], |row| {
            let update = Update {
                source: row.get(0)?,
                path: row.get(1)?,
                name: row.get(2)?,
                installed: row.get(3)?,
                security: row.get(4)?,
            };
            let decision = Decision::new(
                Status::Accepted,
                &row.get::<_, String>(5)?,
                Some(&row.get::<_, String>(6)?),
                row.get(7)?,
            )
            .ok_or(rusqlite::Error::InvalidQuery)?;
            Ok((update, decision))
        })
        .map_err(|_| Error::Storage)?
        .collect::<rusqlite::Result<_>>()
        .map_err(|_| Error::Storage)
    }
    fn set_hold(
        &mut self,
        u: &Update,
        scan: i64,
        generation: i64,
        d: &Decision,
        at: i64,
    ) -> Result<(), Error> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| Error::Storage)?;
        let current:bool=tx.query_row("SELECT ?1 IS (SELECT MAX(id) FROM os_scans) AND ?2 IS (SELECT generation FROM catalogs WHERE id=?3)",
            params![scan,generation,u.source],|r|r.get(0)).map_err(|_|Error::Storage)?;
        if !current {
            return Err(Error::Stale);
        }
        if d.status==Status::Open {
            tx.execute("DELETE FROM update_holds WHERE source=? AND path=? AND name=? AND installed=? AND security=?",
                params![u.source,u.path,u.name,u.installed,u.security])
        } else {
            let review=d.review.as_ref().ok_or(Error::Invalid)?.label();
            tx.execute("INSERT INTO update_holds VALUES (?,?,?,?,?,?,?,?) ON CONFLICT DO UPDATE SET
                reason=excluded.reason,review=excluded.review,recorded_at=excluded.recorded_at",
                params![u.source,u.path,u.name,u.installed,u.security,d.reason,review,at])
        }.map_err(|_|Error::Storage)?;
        tx.commit().map_err(|_| Error::Storage)
    }
}
