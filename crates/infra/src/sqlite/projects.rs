use super::SqliteLog;
use rusqlite::{OptionalExtension, params};
use stacklens_app::{history::HistoryError, projects::*};
pub const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS projects(id INTEGER PRIMARY KEY,root TEXT UNIQUE NOT NULL,active INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS project_search(project INTEGER PRIMARY KEY REFERENCES projects,incomplete INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS project_scans(id INTEGER PRIMARY KEY,project INTEGER NOT NULL REFERENCES projects,at INTEGER NOT NULL,head TEXT);
CREATE TABLE IF NOT EXISTS project_revision_gaps(scan INTEGER PRIMARY KEY REFERENCES project_scans,reason TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS project_history ON project_scans(project,id);
CREATE TABLE IF NOT EXISTS project_tools(scan INTEGER NOT NULL REFERENCES project_scans,file TEXT NOT NULL,manager TEXT NOT NULL,tool TEXT NOT NULL,requested TEXT,installed TEXT NOT NULL,incomplete INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS tools_by_scan ON project_tools(scan);
CREATE TABLE IF NOT EXISTS project_locks(scan INTEGER NOT NULL REFERENCES project_scans,name TEXT NOT NULL,digest TEXT,state TEXT NOT NULL,PRIMARY KEY(scan,name));
CREATE TABLE IF NOT EXISTS project_packages(scan INTEGER NOT NULL,lock TEXT NOT NULL,name TEXT NOT NULL,version TEXT,position TEXT NOT NULL,dev INTEGER NOT NULL, FOREIGN KEY(scan,lock) REFERENCES project_locks);
CREATE INDEX IF NOT EXISTS packages_by_lock ON project_packages(scan,lock);";
impl Projects for SqliteLog {
    fn projects(&self) -> Result<Vec<Project>> {
        if !self
            .0
            .table_exists(None, "projects")
            .map_err(|_| HistoryError)?
        {
            return Ok(vec![]);
        }
        let sql = if self
            .0
            .table_exists(None, "project_search")
            .map_err(|_| HistoryError)?
        {
            "SELECT id,root,active,incomplete FROM projects LEFT JOIN project_search ON project=id ORDER BY id"
        } else {
            "SELECT id,root,active,NULL FROM projects ORDER BY id"
        };
        self.0
            .prepare(sql)
            .and_then(|mut s| {
                s.query_map([], |r| {
                    Ok(Project {
                        id: r.get(0)?,
                        root: r.get(1)?,
                        active: r.get(2)?,
                        search: r
                            .get::<_, Option<bool>>(3)?
                            .map_or(Search::Root, |incomplete| Search::Subfolders { incomplete }),
                    })
                })?
                .collect()
            })
            .map_err(|_| HistoryError)
    }
    fn select(&mut self, root: &str, initial: Search) -> Result<()> {
        let tx = self.0.transaction().map_err(|_| HistoryError)?;
        // Re-adding an active path must preserve its saved scope and any gaps.
        let changed = tx
            .execute(
                "INSERT INTO projects(root,active) VALUES(?,1)
             ON CONFLICT(root) DO UPDATE SET active=1 WHERE projects.active=0",
                [root],
            )
            .map_err(|_| HistoryError)?;
        if let (1, Search::Subfolders { incomplete }) = (changed, initial) {
            tx.execute(
                "INSERT INTO project_search(project,incomplete) SELECT id,? FROM projects WHERE root=?",
                params![incomplete, root],
            ).map_err(|_| HistoryError)?;
        }
        tx.commit().map_err(|_| HistoryError)
    }
    fn deselect(&mut self, id: i64) -> Result<()> {
        let tx = self.0.transaction().map_err(|_| HistoryError)?;
        tx.execute("DELETE FROM project_search WHERE project=?", [id])
            .map_err(|_| HistoryError)?;
        tx.execute("UPDATE projects SET active=0 WHERE id=?", [id])
            .ok()
            .filter(|&n| n == 1)
            .map(|_| ())
            .ok_or(HistoryError)?;
        tx.commit().map_err(|_| HistoryError)
    }
    fn append(&mut self, id: i64, s: Snapshot, search: Search) -> Result<()> {
        let tx = self.0.transaction().map_err(|_| HistoryError)?;
        let scan: i64 = tx
            .query_row(
                "INSERT INTO project_scans(project,at,head)
              SELECT id,?,? FROM projects WHERE id=? AND active=1 RETURNING id",
                params![s.at, s.head.as_ref().ok(), id],
                |r| r.get(0),
            )
            .map_err(|_| HistoryError)?;
        match search {
            Search::Root => tx.execute("DELETE FROM project_search WHERE project=?", [id]),
            Search::Subfolders { incomplete } => tx.execute(
                "INSERT INTO project_search(project,incomplete) VALUES(?,?)
                 ON CONFLICT(project) DO UPDATE SET incomplete=excluded.incomplete",
                params![id, incomplete],
            ),
        }
        .map_err(|_| HistoryError)?;
        if let Err(issue) = s.head {
            let reason = match issue {
                HeadIssue::NoGitDirectory => "absent",
                HeadIssue::Unreadable => "unreadable",
                HeadIssue::Unsupported => "unsupported",
                HeadIssue::NotRecorded => "unknown",
            };
            tx.execute(
                "INSERT INTO project_revision_gaps(scan,reason) VALUES(?,?)",
                params![scan, reason],
            )
            .map_err(|_| HistoryError)?;
        }
        for tool in s.selections {
            tx.execute(
                "INSERT INTO project_tools VALUES(?,?,?,?,?,?,?)",
                params![
                    scan,
                    tool.file,
                    tool.manager,
                    tool.tool,
                    tool.requested,
                    serde_json::to_string(&tool.installed).map_err(|_| HistoryError)?,
                    tool.incomplete
                ],
            )
            .map_err(|_| HistoryError)?;
        }
        for l in s.locks {
            tx.execute(
                "INSERT INTO project_locks VALUES(?,?,?,?)",
                params![scan, l.name, l.digest, l.state],
            )
            .map_err(|_| HistoryError)?;
            let mut insert = tx
                .prepare("INSERT INTO project_packages VALUES(?,?,?,?,?,?)")
                .map_err(|_| HistoryError)?;
            for p in l.packages {
                insert
                    .execute(params![scan, l.name, p.name, p.version, p.position, p.dev])
                    .map_err(|_| HistoryError)?;
            }
        }
        tx.commit().map_err(|_| HistoryError)
    }
    fn latest(&self, id: i64) -> Result<Option<(i64, Snapshot)>> {
        let query = "SELECT id,at,head FROM project_scans WHERE project=? ORDER BY id DESC LIMIT 1";
        self.0
            .query_row(query, [id], |row| {
                let scan: i64 = row.get(0)?;
                Ok((
                    scan,
                    Snapshot {
                        at: row.get(1)?,
                        head: match row.get(2)? {
                            Some(sha) => Ok(sha),
                            None => Err(revision_issue(&self.0, scan)?),
                        },
                        locks: locks(&self.0, scan)?,
                        selections: selections(&self.0, scan)?,
                    },
                ))
            })
            .optional()
            .map_err(|_| HistoryError)
    }
}

fn revision_issue(db: &rusqlite::Connection, scan: i64) -> rusqlite::Result<HeadIssue> {
    // Old scans never recorded this. Reading history must not migrate or inspect disk.
    if !db.table_exists(None, "project_revision_gaps")? {
        return Ok(HeadIssue::NotRecorded);
    }
    let reason: Option<String> = db
        .query_row(
            "SELECT reason FROM project_revision_gaps WHERE scan=?",
            [scan],
            |r| r.get(0),
        )
        .optional()?;
    Ok(match reason.as_deref() {
        Some("absent") => HeadIssue::NoGitDirectory,
        Some("unreadable") => HeadIssue::Unreadable,
        Some("unsupported") => HeadIssue::Unsupported,
        _ => HeadIssue::NotRecorded,
    })
}

fn locks(db: &rusqlite::Connection, scan: i64) -> rusqlite::Result<Vec<Lock>> {
    let mut stmt =
        db.prepare("SELECT name,digest,state FROM project_locks WHERE scan=? ORDER BY name")?;
    stmt.query_map([scan], |r| {
        let name: String = r.get(0)?;
        let packages = if db.table_exists(None, "project_packages")? {
            let mut stmt = db.prepare(
                "SELECT name,version,position,dev FROM project_packages
             WHERE scan=? AND lock=? ORDER BY rowid",
            )?;
            stmt.query_map(params![scan, name], |p| {
                Ok(Package {
                    name: p.get(0)?,
                    version: p.get(1)?,
                    position: p.get(2)?,
                    dev: p.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?
        } else {
            vec![]
        };
        Ok(Lock {
            name,
            digest: r.get(1)?,
            state: r.get(2)?,
            packages,
        })
    })?
    .collect()
}

fn selections(db: &rusqlite::Connection, scan: i64) -> rusqlite::Result<Vec<Selection>> {
    if !db.table_exists(None, "project_tools")? {
        return Ok(vec![]);
    }
    let mut stmt = db.prepare(
        "SELECT file,manager,tool,requested,installed,incomplete FROM project_tools
     WHERE scan=? ORDER BY rowid",
    )?;
    stmt.query_map([scan], |row| {
        let versions: String = row.get(4)?;
        Ok(Selection {
            file: row.get(0)?,
            manager: row.get(1)?,
            tool: row.get(2)?,
            requested: row.get(3)?,
            installed: serde_json::from_str(&versions)
                .map_err(|_| rusqlite::Error::InvalidQuery)?,
            incomplete: row.get(5)?,
        })
    })?
    .collect()
}
