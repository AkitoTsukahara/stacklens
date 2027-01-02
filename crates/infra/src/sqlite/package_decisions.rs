use super::SqliteLog;
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use stacklens_app::{
    decision::{Decision, Error, Status},
    package_decision::{Entry, Store},
};

pub(super) const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS package_decisions(
    id INTEGER PRIMARY KEY,
    source TEXT NOT NULL,scope TEXT NOT NULL,position TEXT NOT NULL,
    name TEXT NOT NULL,version TEXT NOT NULL,advisory TEXT NOT NULL,
    scan INTEGER NOT NULL,generation INTEGER NOT NULL,recorded_at INTEGER NOT NULL,
    status TEXT NOT NULL,reason TEXT NOT NULL,review TEXT
) STRICT;
CREATE INDEX IF NOT EXISTS package_decision_lookup ON package_decisions(source,scope,position,name,advisory,id);";

impl Store for SqliteLog {
    fn append_package_decision(&mut self, e: &Entry, project: Option<i64>) -> Result<(), Error> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| Error::Storage)?;
        let current: bool = tx
            .query_row(
                "SELECT ?1 IS (SELECT generation FROM catalogs WHERE id=?2)
               AND ?3 IS CASE WHEN ?4 IS NULL THEN (SELECT MAX(id) FROM os_scans)
                 ELSE (SELECT MAX(s.id) FROM project_scans s JOIN projects p ON p.id=s.project
                       WHERE p.id=?4 AND p.root=?5 AND p.active=1) END",
                params![e.generation, e.source, e.scan, project, e.scope],
                |row| row.get(0),
            )
            .map_err(|_| Error::Storage)?;
        if !current {
            return Err(Error::Stale);
        }
        let review = e.decision.review.as_ref().map(|d| d.label());
        let duplicate: Option<bool> = tx
            .query_row(
                "SELECT status=?9 AND reason=?10 AND review IS ?11 FROM package_decisions
             WHERE source=?1 AND scope=?2 AND position=?3 AND name=?4 AND version=?5
               AND advisory=?6 AND scan=?7 AND generation=?8 ORDER BY id DESC LIMIT 1",
                params![
                    e.source,
                    e.scope,
                    e.position,
                    e.name,
                    e.version,
                    e.advisory,
                    e.scan,
                    e.generation,
                    e.decision.status.code(),
                    e.decision.reason,
                    review
                ],
                |row| row.get(0),
            )
            .optional()
            .map_err(|_| Error::Storage)?;
        if duplicate != Some(true) {
            tx.execute(
                "INSERT INTO package_decisions(source,scope,position,name,version,advisory,scan,generation,recorded_at,status,reason,review)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                params![e.source,e.scope,e.position,e.name,e.version,e.advisory,e.scan,e.generation,e.at,
                    e.decision.status.code(),e.decision.reason,review]
            ).map_err(|_|Error::Storage)?;
        }
        tx.commit().map_err(|_| Error::Storage)
    }

    fn package_decisions(&self) -> Result<Vec<Entry>, Error> {
        if !self
            .0
            .table_exists(None, "package_decisions")
            .map_err(|_| Error::Storage)?
        {
            return Ok(vec![]);
        }
        let mut stmt=self.0.prepare("SELECT source,scope,position,name,version,advisory,scan,generation,recorded_at,status,reason,review
          FROM package_decisions ORDER BY id DESC").map_err(|_|Error::Storage)?;
        stmt.query_map([], |row| {
            let at = row.get(8)?;
            let status =
                Status::parse(&row.get::<_, String>(9)?).ok_or(rusqlite::Error::InvalidQuery)?;
            let decision = Decision::new(
                status,
                &row.get::<_, String>(10)?,
                row.get::<_, Option<String>>(11)?.as_deref(),
                at,
            )
            .ok_or(rusqlite::Error::InvalidQuery)?;
            Ok(Entry {
                source: row.get(0)?,
                scope: row.get(1)?,
                position: row.get(2)?,
                name: row.get(3)?,
                version: row.get(4)?,
                advisory: row.get(5)?,
                scan: row.get(6)?,
                generation: row.get(7)?,
                at,
                decision,
            })
        })
        .map_err(|_| Error::Storage)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|_| Error::Storage)
    }
}
