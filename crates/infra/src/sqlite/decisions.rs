use super::SqliteLog;
use rusqlite::params;
use stacklens_app::decision::{Decision, Decisions, Entry, Error, Status, Target};

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS decisions (
    id INTEGER PRIMARY KEY,
    scan INTEGER NOT NULL REFERENCES os_scans(id),
    generation INTEGER NOT NULL,
    path TEXT NOT NULL,
    advisory TEXT NOT NULL,
    recorded_at INTEGER NOT NULL,
    status TEXT NOT NULL,
    reason TEXT NOT NULL,
    review TEXT
) STRICT;";

impl Decisions for SqliteLog {
    fn append_decision(&mut self, event: &Entry) -> Result<(), Error> {
        let t = &event.target;
        let d = &event.decision;
        let count=self.0.execute(
            "INSERT INTO decisions(scan,generation,path,advisory,recorded_at,status,reason,review)
             SELECT ?1,?2,?3,?4,?5,?6,?7,?8
             WHERE ?1=(SELECT MAX(id) FROM os_scans)
             AND ?2=(SELECT generation FROM catalogs WHERE id='composer')",
            params![t.scan,t.generation,t.path,t.advisory,event.at,d.status.code(),d.reason,d.review.as_ref().map(|r|r.label())]
        ).map_err(|_|Error::Storage)?;
        if count == 1 {
            Ok(())
        } else {
            Err(Error::Stale)
        }
    }
    fn decisions(&self) -> Result<Vec<Entry>, Error> {
        if !self
            .0
            .table_exists(None, "decisions")
            .map_err(|_| Error::Storage)?
        {
            return Ok(vec![]);
        }
        let mut stmt=self.0.prepare(
            "SELECT scan,generation,path,advisory,recorded_at,status,reason,review FROM decisions ORDER BY id DESC"
        ).map_err(|_|Error::Storage)?;
        stmt.query_map([], |row| {
            let status =
                Status::parse(&row.get::<_, String>(5)?).ok_or(rusqlite::Error::InvalidQuery)?;
            let at = row.get(4)?;
            let decision = Decision::new(
                status,
                &row.get::<_, String>(6)?,
                row.get::<_, Option<String>>(7)?.as_deref(),
                at,
            )
            .ok_or(rusqlite::Error::InvalidQuery)?;
            Ok(Entry {
                target: Target {
                    scan: row.get(0)?,
                    generation: row.get(1)?,
                    path: row.get(2)?,
                    advisory: row.get(3)?,
                },
                at,
                decision,
            })
        })
        .map_err(|_| Error::Storage)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|_| Error::Storage)
    }
}
