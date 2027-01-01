//! Bounded reads of fixed metadata files. Do not follow links below a scan root.
use stacklens_app::collection::{Failure, Gap, Observations};
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::Path;

pub fn directory(path: &Path) -> Result<bool, Failure> {
    match path.symlink_metadata() {
        Ok(m) if m.is_dir() => Ok(true),
        Ok(m) if m.is_symlink() => Err(Failure::UnsupportedFormat),
        Ok(_) => Err(Failure::InvalidMetadata),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(_) => Err(Failure::Unreadable),
    }
}

pub fn json(path: &Path, limit: u64) -> Result<serde_json::Value, Failure> {
    let meta = path.symlink_metadata().map_err(|_| Failure::Unreadable)?;
    if !meta.is_file() {
        return Err(Failure::InvalidMetadata);
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(limit + 1).read_to_end(&mut bytes))
        .map_err(|_| Failure::Unreadable)?;
    if bytes.len() as u64 > limit {
        return Err(Failure::LimitExceeded);
    }
    serde_json::from_slice(&bytes).map_err(|_| Failure::InvalidMetadata)
}

pub fn gap(results: &mut Observations, path: &Path, reason: Failure) {
    results.gaps.push(Gap {
        path: path.to_string_lossy().into_owned(),
        reason,
    });
}

pub fn entries(results: &mut Observations, dir: &Path, limit: usize) -> Vec<std::path::PathBuf> {
    let mut paths = vec![];
    let Ok(entries) = fs::read_dir(dir) else {
        gap(results, dir, Failure::Unreadable);
        return paths;
    };
    for (i, entry) in entries.enumerate() {
        if i >= limit {
            gap(results, dir, Failure::LimitExceeded);
            break;
        }
        match entry {
            Ok(e) => paths.push(e.path()),
            Err(_) => gap(results, dir, Failure::Unreadable),
        }
    }
    paths.sort();
    paths
}
