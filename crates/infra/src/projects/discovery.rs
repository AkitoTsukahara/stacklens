//! Explicit, bounded traversal. Reopen all components without following links
//! both when listing directories and when reading a candidate lockfile.
use super::{Lock, locks, read};
use rustix::fs::{CWD, Dir, FileType, Mode, OFlags, openat};
use std::{
    collections::VecDeque,
    path::{Component, Path, PathBuf},
};

const DEPTH: usize = 8;
const DIRECTORIES: usize = 4096;
const ENTRIES: usize = 50_000;
const FILES: usize = 64;
const BYTES: u64 = 32 * 1024 * 1024;

fn directory(path: &Path) -> Option<Dir> {
    let flags =
        OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let mut fd = openat(CWD, "/", flags, Mode::empty()).ok()?;
    let mut parts = path.components();
    if parts.next() != Some(Component::RootDir) {
        return None;
    }
    for part in parts {
        let Component::Normal(name) = part else {
            return None;
        };
        fd = openat(&fd, name, flags, Mode::empty()).ok()?;
    }
    Dir::new(fd).ok()
}

pub(super) fn collect(root: &Path, locks: &mut Vec<Lock>) -> bool {
    let mut queue = VecDeque::from([PathBuf::new()]);
    let mut files = vec![];
    let mut entries = 0;
    let mut dirs = 1;
    let mut incomplete = false;
    'search: while let Some(relative) = queue.pop_front() {
        let Some(dir) = directory(&root.join(&relative)) else {
            incomplete = true;
            continue;
        };
        let mut children = vec![];
        for entry in dir {
            entries += 1;
            if entries > ENTRIES {
                incomplete = true;
                break 'search;
            }
            let Ok(entry) = entry else {
                incomplete = true;
                break;
            };
            let Ok(name) = entry.file_name().to_str() else {
                incomplete = true;
                continue;
            };
            if name.starts_with('.')
                || matches!(
                    name.to_ascii_lowercase().as_str(),
                    "node_modules" | "vendor" | "target" | "dist" | "build" | "coverage"
                )
            {
                continue;
            }
            if name.chars().any(char::is_control) {
                incomplete = true;
                continue;
            }
            match entry.file_type() {
                FileType::Directory => {
                    if relative.components().count() >= DEPTH || dirs >= DIRECTORIES {
                        incomplete = true;
                        continue;
                    }
                    dirs += 1;
                    children.push(relative.join(name));
                }
                FileType::RegularFile
                    if !relative.as_os_str().is_empty()
                        && matches!(name, "package-lock.json" | "composer.lock") =>
                {
                    if files.len() == FILES {
                        incomplete = true;
                        break 'search;
                    }
                    files.push(relative.join(name))
                }
                FileType::Unknown => incomplete = true,
                _ => {}
            }
        }
        children.sort();
        queue.extend(children);
    }
    files.sort();
    let mut remaining = BYTES;
    for relative in files {
        let name = relative.to_string_lossy().into_owned();
        let lock = match read(&root.join(&relative), remaining.min(16 * 1024 * 1024)) {
            Ok(bytes) => {
                remaining -= bytes.len() as u64;
                locks::parse(name, &bytes)
            }
            Err("Size limit exceeded") => {
                incomplete = true;
                break;
            }
            Err(_) => Lock {
                name,
                digest: None,
                packages: vec![],
                state: "Unreadable or unsafe".into(),
            },
        };
        locks.push(lock);
    }
    incomplete
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};
    #[test]
    fn only_supported_files_in_selected_subtree_are_read() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap().join("demo");
        for sub in [
            "scripts",
            "apps/blog",
            "node_modules/tool",
            ".hidden",
            "vendor/lib",
            "build",
            "target",
            "dist",
            "coverage",
        ] {
            fs::create_dir_all(root.join(sub)).unwrap();
            fs::write(
                root.join(sub).join("composer.lock"),
                r#"{"packages":[{"name":"demo/app","version":"1.0.0"}]}"#,
            )
            .unwrap();
        }
        fs::write(
            root.join("scripts/package-lock.json"),
            r#"{"lockfileVersion":3,"packages":{"node_modules/tool":{"version":"1.2.3"}}}"#,
        )
        .unwrap();
        symlink(tmp.path(), root.join("outside")).unwrap();
        symlink(
            root.join("scripts/package-lock.json"),
            root.join("apps/package-lock.json"),
        )
        .unwrap();
        let mut locks = vec![];
        assert!(!collect(&root, &mut locks));
        assert_eq!(
            locks.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(),
            [
                "apps/blog/composer.lock",
                "scripts/composer.lock",
                "scripts/package-lock.json"
            ]
        );
        assert_eq!(locks[0].packages[0].name, "demo/app");
        assert_eq!(locks[2].packages[0].name, "tool");
        assert!(collect(&root.join("outside"), &mut vec![]));
    }
    #[test]
    fn depth_and_file_limits_report_incomplete() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("a/".repeat(DEPTH + 1))).unwrap();
        assert!(collect(&root, &mut vec![]));
        for i in 0..=FILES {
            let path = root.join(i.to_string());
            fs::create_dir(&path).unwrap();
            fs::write(path.join("package-lock.json"), "invalid").unwrap();
        }
        let mut locks = vec![];
        assert!(collect(&root, &mut locks));
        assert_eq!(locks.len(), FILES);
        assert!(locks.iter().all(Lock::incomplete));
    }
}
