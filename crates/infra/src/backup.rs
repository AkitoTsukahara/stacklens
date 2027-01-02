//! Private, self-contained SQLite snapshots. Never copy the full development
//! environment, browser sessions, resources, or files from project directories.
use rusqlite::{Connection, OpenFlags};
use sha2::{Digest, Sha256};
use stacklens_app::backup::{Archive, Error, Id};
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

const DB: &str = "stacklens.sqlite";
const KEY: &str = "app-key";
const SUM: &str = "sha256";
type Result<T> = std::result::Result<T, Error>;
fn storage<T>(_: T) -> Error {
    Error::Storage
}
fn invalid<T>(_: T) -> Error {
    Error::Invalid
}

fn directory(path: &Path, private: bool) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(m) if m.is_dir() && (!private || m.mode() & 0o077 == 0) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        _ => Err(Error::Invalid),
    }
}
fn regular(path: &Path, private: bool) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() && m.nlink() == 1 && (!private || m.mode() & 0o077 == 0) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        _ => Err(Error::Invalid),
    }
}
fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(storage)?;
    file.write_all(bytes).map_err(storage)?;
    file.sync_all().map_err(storage)
}
fn read_key(path: &Path, backup: bool) -> Result<String> {
    if !regular(path, backup)? {
        return Err(Error::Invalid);
    }
    let mut text = String::new();
    File::open(path)
        .map_err(storage)?
        .take(65537)
        .read_to_string(&mut text)
        .map_err(invalid)?;
    if text.len() > 65536 {
        return Err(Error::Invalid);
    }
    let mut keys = text
        .lines()
        .filter_map(|s| s.strip_prefix("APP_KEY=base64:"));
    let key = keys.next().ok_or(Error::Invalid)?;
    if keys.next().is_some()
        || key.len() != 44
        || !key.ends_with('=')
        || !key.as_bytes()[..43]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
    {
        return Err(Error::Invalid);
    }
    let line = format!("APP_KEY=base64:{key}\n");
    if backup && line != text {
        return Err(Error::Invalid);
    }
    Ok(line)
}
fn digest(db: &Path, key: &str) -> Result<String> {
    let mut hash = Sha256::new();
    hash.update(b"StackLens backup 1\n");
    hash.update(key.as_bytes());
    io::copy(&mut File::open(db).map_err(storage)?, &mut hash).map_err(storage)?;
    Ok(format!("{:x}\n", hash.finalize()))
}
fn readonly(path: &Path) -> Result<Connection> {
    Connection::open_with_flags(
        path.parent()
            .ok_or(Error::Invalid)?
            .canonicalize()
            .map_err(storage)?
            .join(path.file_name().ok_or(Error::Invalid)?),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .map_err(storage)
}
fn verify(db: &Path) -> Result<()> {
    let conn = readonly(db)?;
    conn.pragma_update(None, "trusted_schema", false)
        .map_err(invalid)?;
    if !conn.table_exists(None, "os_scans").map_err(invalid)?
        || conn
            .query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
            .map_err(invalid)?
            != "ok"
        || conn
            .prepare("PRAGMA foreign_key_check")
            .map_err(invalid)?
            .exists([])
            .map_err(invalid)?
    {
        return Err(Error::Invalid);
    }
    conn.prepare("SELECT id,source,unix_seconds,outcome,version,build FROM os_scans")
        .map_err(invalid)?;
    Ok(())
}

pub struct LocalArchive {
    storage: PathBuf,
    env: PathBuf,
    root: PathBuf,
    pub packaged: bool,
}
pub struct Staged {
    dir: PathBuf,
    key: String,
}
impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}
impl LocalArchive {
    pub fn new(database: &Path) -> Result<Self> {
        let storage = database.parent().ok_or(Error::Invalid)?;
        let base = storage.parent().ok_or(Error::Invalid)?;
        if database.file_name() != Some(DB.as_ref())
            || storage.file_name() != Some("storage".as_ref())
            || !directory(storage, false)?
        {
            return Err(Error::Invalid);
        }
        let packaged = base.ends_with("Library/Application Support/StackLens");
        let root = if packaged {
            base.with_file_name("StackLens Backups")
        } else {
            storage.join("backups")
        };
        Ok(Self {
            storage: storage.into(),
            env: base.join(".env"),
            root,
            packaged,
        })
    }
    fn allocate(&self, now: i64) -> Result<(Id, Staged)> {
        if !directory(&self.root, true)? {
            DirBuilder::new()
                .mode(0o700)
                .create(&self.root)
                .map_err(storage)?;
        }
        for n in 0..1000 {
            let id = Id::parse(&format!("sl-{now:010}-{n:03}")).ok_or(Error::Invalid)?;
            let dir = self.root.join(format!(".pending-{}", id.label()));
            if self.root.join(id.label()).symlink_metadata().is_ok()
                || self
                    .root
                    .join(format!("rescue-{}", id.label()))
                    .symlink_metadata()
                    .is_ok()
            {
                continue;
            }
            match DirBuilder::new().mode(0o700).create(&dir) {
                Ok(()) => {
                    return Ok((
                        id,
                        Staged {
                            dir,
                            key: String::new(),
                        },
                    ));
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(_) => return Err(Error::Storage),
            }
        }
        Err(Error::Busy)
    }
    fn database(&self) -> PathBuf {
        self.storage.join(DB)
    }
    fn check_offline(&self) -> Result<()> {
        for suffix in ["-wal", "-shm", "-journal"] {
            if regular(&self.storage.join(format!("{DB}{suffix}")), false)? {
                return Err(Error::Busy);
            }
        }
        Ok(())
    }
}
impl Archive for LocalArchive {
    type Staged = Staged;
    fn list(&self) -> Result<Vec<Id>> {
        if !directory(&self.root, true)? {
            return Ok(vec![]);
        }
        let mut result = vec![];
        for entry in fs::read_dir(&self.root).map_err(storage)? {
            let entry = entry.map_err(storage)?;
            let Some(id) = Id::parse(&entry.file_name().to_string_lossy()) else {
                continue;
            };
            let path = entry.path();
            if directory(&path, true).unwrap_or(false)
                && [KEY, DB, SUM]
                    .iter()
                    .all(|file| regular(&path.join(file), true).unwrap_or(false))
            {
                result.push(id)
            }
        }
        result.sort_unstable_by(|a, b| b.cmp(a));
        Ok(result)
    }
    fn save(&self, now: i64) -> Result<Id> {
        let db = self.database();
        if !regular(&db, false)? || db.metadata().map_err(storage)?.len() == 0 {
            return Err(Error::Empty);
        }
        let key = read_key(&self.env, false)?;
        let (id, stage) = self.allocate(now)?;
        let file = stage.dir.join(DB);
        write(&file, &[])?;
        readonly(&db)?
            .backup("main", &file, None::<fn(rusqlite::backup::Progress)>)
            .map_err(storage)?;
        verify(&file)?;
        File::open(&file)
            .map_err(storage)?
            .sync_all()
            .map_err(storage)?;
        write(&stage.dir.join(KEY), key.as_bytes())?;
        write(&stage.dir.join(SUM), digest(&file, &key)?.as_bytes())?;
        fs::rename(&stage.dir, self.root.join(id.label())).map_err(storage)?;
        Ok(id)
    }
    fn stage(&self, id: &Id) -> Result<Staged> {
        self.check_offline()?;
        let dir = self.root.join(id.label());
        if !directory(&self.root, true)? || !directory(&dir, true)? {
            return Err(Error::Invalid);
        }
        let key = read_key(&dir.join(KEY), true)?;
        if regular(&self.env, false)? {
            if read_key(&self.env, false)? != key {
                return Err(Error::KeyMismatch);
            }
        } else if !self.packaged || regular(&self.database(), false)? {
            return Err(Error::KeyMismatch);
        }
        let sum = dir.join(SUM);
        let source = dir.join(DB);
        if !regular(&sum, true)?
            || sum.metadata().map_err(storage)?.len() != 65
            || !regular(&source, true)?
        {
            return Err(Error::Invalid);
        }
        // Work on a private copy, never open an untrusted database in its
        // original directory (where SQLite may discover extra journal files).
        let tmp = self
            .storage
            .join(format!(".restore-{}-{}", id.label(), std::process::id()));
        DirBuilder::new()
            .mode(0o700)
            .create(&tmp)
            .map_err(storage)?;
        let stage = Staged { dir: tmp, key };
        let file = stage.dir.join(DB);
        copy_private(&source, &file)?;
        if digest(&file, &stage.key)? != fs::read_to_string(sum).map_err(invalid)? {
            return Err(Error::Invalid);
        }
        verify(&file)?;
        Ok(stage)
    }
    fn preserve(&self, now: i64) -> Result<Option<String>> {
        let db = self.database();
        if !regular(&db, false)? || db.metadata().map_err(storage)?.len() == 0 {
            return Ok(None);
        }
        match verify(&db).and_then(|_| self.save(now)) {
            Ok(id) => Ok(Some(id.label().to_owned())),
            Err(Error::Invalid) => {
                // A damaged database must not prevent recovery. Save its raw
                // bytes separately, never offer it as a restorable snapshot.
                let (id, stage) = self.allocate(now)?;
                let label = format!("rescue-{}", id.label());
                copy_private(&db, &stage.dir.join(DB))?;
                fs::rename(&stage.dir, self.root.join(&label)).map_err(storage)?;
                Ok(Some(label))
            }
            Err(e) => Err(e),
        }
    }
    fn install(&self, stage: Staged) -> Result<()> {
        self.check_offline()?;
        if !regular(&self.env, false)? {
            let key = stage.dir.join(KEY);
            write(&key, stage.key.as_bytes())?;
            fs::hard_link(&key, &self.env).map_err(storage)?;
        }
        fs::rename(stage.dir.join(DB), self.database()).map_err(storage)
    }
}
fn copy_private(from: &Path, to: &Path) -> Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(to)
        .map_err(storage)?;
    io::copy(&mut File::open(from).map_err(storage)?, &mut file).map_err(storage)?;
    file.sync_all().map_err(storage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use stacklens_app::backup::restore;
    use std::os::unix::fs::symlink;

    fn setup() -> (tempfile::TempDir, LocalArchive) {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("Library/Application Support/StackLens");
        fs::create_dir_all(state.join("storage")).unwrap();
        let a = LocalArchive::new(&state.join("storage").join(DB)).unwrap();
        assert_eq!(a.save(100), Err(Error::Empty));
        write(
            &a.env,
            format!("APP_KEY=base64:{}=\nOTHER=secret\n", "A".repeat(43)).as_bytes(),
        )
        .unwrap();
        crate::sqlite::SqliteLog::open(&a.database()).unwrap();
        (tmp, a)
    }
    fn count(a: &LocalArchive) -> i64 {
        readonly(&a.database())
            .unwrap()
            .query_row("select count(*) from os_scans", [], |r| r.get(0))
            .unwrap()
    }
    #[test]
    fn round_trip_preserves_current_data_and_recovers_after_state_loss() {
        let (_tmp, a) = setup();
        let id = a.save(100).unwrap();
        let path = a.root.join(id.label());
        assert_eq!(fs::read_dir(&path).unwrap().count(), 3);
        assert!(
            !fs::read_to_string(path.join(KEY))
                .unwrap()
                .contains("secret")
        );
        Connection::open(a.database()).unwrap().execute("insert into os_scans(source,unix_seconds,outcome) values ('fixture',100,'unsupported')",[]).unwrap();
        let other = Id::parse(&restore(&a, &id, 100).unwrap().unwrap()).unwrap();
        assert_eq!(a.list().unwrap(), [other.clone(), id]);
        assert_eq!(count(&a), 0);
        fs::remove_file(&a.env).unwrap();
        fs::remove_file(a.database()).unwrap();
        assert_eq!(restore(&a, &other, 102), Ok(None));
        assert_eq!(count(&a), 1);
        assert_eq!(read_key(&a.env, true).unwrap().len(), 60);
        fs::write(a.database(), b"damaged").unwrap();
        let rescued = restore(&a, &other, 103).unwrap().unwrap();
        assert_eq!(fs::read(a.root.join(rescued).join(DB)).unwrap(), b"damaged");
        assert_eq!(count(&a), 1);
    }

    #[test]
    fn reject_busy_mismatched_damaged_or_linked_input_without_changes() {
        let (_tmp, a) = setup();
        let id = a.save(123).unwrap();
        let original = fs::read(a.database()).unwrap();
        let sidecar = a.storage.join(format!("{DB}-wal"));
        write(&sidecar, &[]).unwrap();
        assert_eq!(restore(&a, &id, 124), Err(Error::Busy));
        fs::remove_file(sidecar).unwrap();
        let key = fs::read(&a.env).unwrap();
        fs::write(&a.env, format!("APP_KEY=base64:{}=\n", "B".repeat(43))).unwrap();
        assert_eq!(restore(&a, &id, 124), Err(Error::KeyMismatch));
        fs::write(&a.env, key).unwrap();
        let source = a.root.join(id.label()).join(DB);
        fs::write(&source, b"not a database").unwrap();
        assert_eq!(restore(&a, &id, 124), Err(Error::Invalid));
        assert_eq!(a.list().unwrap().len(), 1);
        fs::remove_file(&source).unwrap();
        symlink(a.database(), source).unwrap();
        assert!(a.list().unwrap().is_empty());
        assert_eq!(restore(&a, &id, 124), Err(Error::Invalid));
        assert_eq!(fs::read(a.database()).unwrap(), original);
    }
}
