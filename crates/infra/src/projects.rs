use rustix::fs::{CWD, Mode, OFlags, openat};
mod locks;
pub(crate) mod tools;
use stacklens_app::projects::{Lock, Snapshot, WorkingTree};
use std::{fs::File, io::Read, path::Path};

pub struct Local;
pub fn resolve(input: &str) -> Option<String> {
    let path = Path::new(input);
    if !path.is_absolute()
        || input.chars().any(char::is_control)
        || path.symlink_metadata().ok()?.file_type().is_symlink()
    {
        return None;
    }
    let path = path.canonicalize().ok()?;
    if path.parent().is_none() || !path.is_dir() {
        return None;
    }
    path.to_str().map(str::to_owned)
}

// Reopen each component relative to a pinned directory, even after registration.
fn read(path: &Path, limit: u64) -> Result<Vec<u8>, &'static str> {
    use rustix::io::Errno;
    let flags = OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::RDONLY;
    let dir_flags = flags | OFlags::DIRECTORY;
    let error = |e| {
        if e == Errno::NOENT {
            "Missing"
        } else {
            "Unreadable or unsafe"
        }
    };
    let mut dir = openat(CWD, "/", dir_flags, Mode::empty()).map_err(error)?;
    let mut parts = path.components().peekable();
    if parts.next() != Some(std::path::Component::RootDir) {
        return Err("Unsafe path");
    }
    while let Some(part) = parts.next() {
        let std::path::Component::Normal(name) = part else {
            return Err("Unsafe path");
        };
        if parts.peek().is_some() {
            dir = openat(&dir, name, dir_flags, Mode::empty())
                .map_err(|_| "Directory unavailable or unsafe")?;
        } else {
            let file = File::from(openat(&dir, name, flags, Mode::empty()).map_err(error)?);
            if !file.metadata().is_ok_and(|m| m.is_file()) {
                return Err("Not a regular file");
            }
            let mut data = vec![];
            file.take(limit + 1)
                .read_to_end(&mut data)
                .map_err(|_| "Unreadable")?;
            return if data.len() as u64 > limit {
                Err("Size limit exceeded")
            } else {
                Ok(data)
            };
        }
    }
    Err("Unsafe path")
}
fn context(root: &Path) -> Option<String> {
    let git = root.join(".git");
    let mut sha = String::from_utf8(read(&git.join("HEAD"), 512).ok()?).ok()?;
    if let Some(branch) = sha.trim().strip_prefix("ref: refs/heads/") {
        if !branch.split('/').all(|p| {
            !p.is_empty()
                && !p.starts_with('.')
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
        }) {
            return None;
        }
        sha = String::from_utf8(read(&git.join("refs/heads").join(branch), 128).ok()?).ok()?;
    }
    let sha = sha.trim();
    (matches!(sha.len(), 40 | 64) && sha.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| sha.to_owned())
}
impl WorkingTree for Local {
    fn observe(&self, root: &str, at: i64) -> Snapshot {
        let root = Path::new(root);
        let locks = ["composer.lock", "package-lock.json"].map(|file| {
            let name = file.to_owned();
            match read(&root.join(file), 16 * 1024 * 1024) {
                Ok(data) => locks::parse(name, &data),
                Err(reason) => Lock {
                    name,
                    digest: None,
                    packages: vec![],
                    state: reason.into(),
                },
            }
        });
        Snapshot {
            at,
            head: context(root),
            locks: locks.into(),
            selections: tools::collect(root),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_folder_and_replaced_root_are_not_empty_projects() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("app");
        std::fs::create_dir(&root).unwrap();
        let selected = resolve(root.to_str().unwrap()).unwrap();
        std::fs::remove_dir(&root).unwrap();
        assert!(
            Local
                .observe(&selected, 10)
                .locks
                .iter()
                .all(|l| l.state.contains("unavailable"))
        );
        std::fs::write(tmp.path().join("composer.lock"), "{}").unwrap();
        std::os::unix::fs::symlink(tmp.path(), &root).unwrap();
        assert!(
            Local
                .observe(&selected, 11)
                .locks
                .iter()
                .all(|l| l.digest.is_none())
        );
    }
}
