use rustix::fs::{CWD, Mode, OFlags, openat};
mod discovery;
mod locks;
pub mod picker;
pub(crate) mod tools;
use stacklens_app::projects::{HeadIssue, Lock, Revision, Search, Snapshot, WorkingTree};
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
            dir = openat(&dir, name, dir_flags, Mode::empty()).map_err(|e| {
                if name == ".git" && e == Errno::NOENT && parts.clone().count() == 1 {
                    "Missing .git"
                } else {
                    "Directory unavailable or unsafe"
                }
            })?;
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
fn context(root: &Path) -> Revision {
    let git = root.join(".git");
    let bytes = read(&git.join("HEAD"), 512).map_err(|reason| match reason {
        "Missing .git" => HeadIssue::NoGitDirectory,
        _ => HeadIssue::Unreadable,
    })?;
    let mut sha = String::from_utf8(bytes).map_err(|_| HeadIssue::Unsupported)?;
    if let Some(branch) = sha.trim().strip_prefix("ref: refs/heads/") {
        if !branch.split('/').all(|p| {
            !p.is_empty()
                && !p.starts_with('.')
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
        }) {
            return Err(HeadIssue::Unsupported);
        }
        let bytes =
            read(&git.join("refs/heads").join(branch), 128).map_err(|_| HeadIssue::Unreadable)?;
        sha = String::from_utf8(bytes).map_err(|_| HeadIssue::Unsupported)?;
    }
    let sha = sha.trim();
    (matches!(sha.len(), 40 | 64) && sha.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| sha.to_owned())
        .ok_or(HeadIssue::Unsupported)
}
impl WorkingTree for Local {
    fn observe(&self, root: &str, at: i64, subfolders: bool) -> (Snapshot, Search) {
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
        let mut locks = Vec::from(locks);
        let search = if subfolders {
            Search::Subfolders {
                incomplete: discovery::collect(root, &mut locks),
            }
        } else {
            Search::Root
        };
        (
            Snapshot {
                at,
                head: context(root),
                locks,
                selections: tools::collect(root),
            },
            search,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revision_scope_is_the_selected_directory_only() {
        use std::fs;
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let git = root.join(".git");
        let child = root.join("child");
        fs::create_dir(&child).unwrap();
        fs::create_dir_all(git.join("refs/heads")).unwrap();
        let head = git.join("HEAD");
        let sha = "a".repeat(40);
        fs::write(&head, &sha).unwrap();
        assert_eq!(context(&root), Ok(sha.clone()));
        assert_eq!(context(&child), Err(HeadIssue::NoGitDirectory));
        fs::write(&head, "ref: refs/heads/main").unwrap();
        assert_eq!(context(&root), Err(HeadIssue::Unreadable));
        fs::write(git.join("refs/heads/main"), &sha).unwrap();
        assert_eq!(context(&root), Ok(sha));
        for value in ["ref: refs/tags/main", "ref: refs/heads/../main", "invalid"] {
            fs::write(&head, value).unwrap();
            assert_eq!(context(&root), Err(HeadIssue::Unsupported));
        }
        std::os::unix::fs::symlink(&git, child.join(".git")).unwrap();
        assert_eq!(context(&child), Err(HeadIssue::Unreadable));
    }

    #[test]
    fn missing_folder_and_replaced_root_are_not_empty_projects() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("app");
        std::fs::create_dir(&root).unwrap();
        let selected = resolve(root.to_str().unwrap()).unwrap();
        std::fs::remove_dir(&root).unwrap();
        assert!(
            Local
                .observe(&selected, 10, true)
                .0
                .locks
                .iter()
                .all(|l| l.state.contains("unavailable"))
        );
        std::fs::write(tmp.path().join("composer.lock"), "{}").unwrap();
        std::os::unix::fs::symlink(tmp.path(), &root).unwrap();
        assert!(
            Local
                .observe(&selected, 11, true)
                .0
                .locks
                .iter()
                .all(|l| l.digest.is_none())
        );
    }
}
