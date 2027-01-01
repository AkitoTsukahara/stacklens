use super::SqliteLog;
use stacklens_app::github::*;
pub const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS repositories(id INTEGER PRIMARY KEY,slug TEXT UNIQUE NOT NULL,active INTEGER NOT NULL);";
impl Repositories for SqliteLog {
    fn repositories(&self) -> Result<Vec<Repository>> {
        if !self
            .0
            .table_exists(None, "repositories")
            .map_err(|_| Failure::Storage)?
        {
            return Ok(vec![]);
        }
        self.0
            .prepare("SELECT id,slug,active FROM repositories ORDER BY id")
            .and_then(|mut s| {
                s.query_map([], |row| {
                    let name: String = row.get(1)?;
                    Ok(Repository {
                        id: row.get(0)?,
                        slug: Slug::parse(&name).ok_or(rusqlite::Error::InvalidQuery)?,
                        active: row.get(2)?,
                    })
                })?
                .collect()
            })
            .map_err(|_| Failure::Storage)
    }
    fn enable(&mut self, slug: &Slug) -> Result<()> {
        self.0.execute("INSERT INTO repositories(slug,active) VALUES(?,1) ON CONFLICT(slug) DO UPDATE SET active=1",[slug.name()]).map(|_|()).map_err(|_|Failure::Storage)
    }
    fn disable(&mut self, id: i64) -> Result<()> {
        self.0
            .execute("UPDATE repositories SET active=0 WHERE id=?", [id])
            .ok()
            .filter(|n| *n == 1)
            .map(|_| ())
            .ok_or(Failure::Inactive)
    }
}
