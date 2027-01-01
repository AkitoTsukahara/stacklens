use super::SqliteLog;
use rusqlite::{OptionalExtension, params};
use stacklens_app::{history::HistoryError, projects::*};
pub const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS projects(id INTEGER PRIMARY KEY,root TEXT UNIQUE NOT NULL,active INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS project_scans(id INTEGER PRIMARY KEY,project INTEGER NOT NULL REFERENCES projects,at INTEGER NOT NULL,head TEXT);
CREATE INDEX IF NOT EXISTS project_history ON project_scans(project,id);
CREATE TABLE IF NOT EXISTS project_locks(scan INTEGER NOT NULL REFERENCES project_scans,name TEXT NOT NULL,digest TEXT,state TEXT NOT NULL,PRIMARY KEY(scan,name));";
impl Projects for SqliteLog {
    fn projects(&self) -> Result<Vec<Project>> {
        if !self
            .0
            .table_exists(None, "projects")
            .map_err(|_| HistoryError)?
        {
            return Ok(vec![]);
        }
        self.0
            .prepare("SELECT id,root,active FROM projects ORDER BY id")
            .and_then(|mut s| {
                s.query_map([], |r| {
                    Ok(Project {
                        id: r.get(0)?,
                        root: r.get(1)?,
                        active: r.get(2)?,
                    })
                })?
                .collect()
            })
            .map_err(|_| HistoryError)
    }
    fn select(&mut self, root: &str) -> Result<()> {
        self.0.execute("INSERT INTO projects(root,active) VALUES(?,1) ON CONFLICT(root) DO UPDATE SET active=1",[root]).map(|_|()).map_err(|_|HistoryError)
    }
    fn deselect(&mut self, id: i64) -> Result<()> {
        self.0
            .execute("UPDATE projects SET active=0 WHERE id=?", [id])
            .ok()
            .filter(|&n| n == 1)
            .map(|_| ())
            .ok_or(HistoryError)
    }
    fn append(&mut self, id: i64, s: Snapshot) -> Result<()> {
        let tx = self.0.transaction().map_err(|_| HistoryError)?;
        let scan:i64=tx.query_row("INSERT INTO project_scans(project,at,head) SELECT id,?,? FROM projects WHERE id=? AND active=1 RETURNING id",params![s.at,s.head,id],|r|r.get(0)).map_err(|_|HistoryError)?;
        for l in s.locks {
            tx.execute(
                "INSERT INTO project_locks VALUES(?,?,?,?)",
                params![scan, l.name, l.digest, l.state],
            )
            .map_err(|_| HistoryError)?;
        }
        tx.commit().map_err(|_| HistoryError)
    }
    fn latest(&self, id: i64) -> Result<Option<Snapshot>> {
        self.0.query_row("SELECT id,at,head FROM project_scans WHERE project=? ORDER BY id DESC LIMIT 1",[id],|r|{
            let scan:i64=r.get(0)?;
            let locks=self.0.prepare("SELECT name,digest,state FROM project_locks WHERE scan=? ORDER BY name")?.query_map([scan],|r|Ok(Lock{name:r.get(0)?,digest:r.get(1)?,state:r.get(2)?}))?.collect::<rusqlite::Result<_>>()?;
            Ok(Snapshot{at:r.get(1)?,head:r.get(2)?,locks})
        }).optional().map_err(|_|HistoryError)
    }
}
