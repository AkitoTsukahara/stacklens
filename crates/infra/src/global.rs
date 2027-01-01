//! Only inspect package metadata under known global roots. Never load user configuration.
mod composer;
mod npm;
use crate::metadata::{directory, gap};
pub use composer::ComposerGlobals;
pub use npm::NpmGlobals;
use stacklens_app::collection::{Failure, Observations};
use std::collections::BTreeSet;
use std::env;
use std::path::{Path, PathBuf};

fn extra_roots(key: &str) -> Vec<PathBuf> {
    env::var_os(key)
        .map(|v| {
            env::split_paths(&v)
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn scan_roots(roots: Vec<PathBuf>, inspect: fn(&Path, &mut Observations)) -> Observations {
    let mut results = Observations::default();
    let mut seen = BTreeSet::new();
    for (index, path) in roots.into_iter().enumerate() {
        if index >= 64 {
            gap(&mut results, &path, Failure::LimitExceeded);
            break;
        }
        if !path.is_absolute() || path.to_str().is_none() {
            gap(&mut results, &path, Failure::UnsupportedFormat);
            continue;
        }
        match directory(&path) {
            Ok(false) => continue,
            Err(reason) => {
                gap(&mut results, &path, reason);
                continue;
            }
            Ok(true) => (),
        }
        let Ok(root) = path.canonicalize() else {
            gap(&mut results, &path, Failure::Unreadable);
            continue;
        };
        let Some(name) = root.to_str() else {
            gap(&mut results, &path, Failure::UnsupportedFormat);
            continue;
        };
        if !seen.insert(root.clone()) {
            continue;
        }
        let before = results.gaps.len();
        inspect(&root, &mut results);
        if before == results.gaps.len() {
            results.checked_environments.insert(name.into());
        }
    }
    results
}

fn version(value: &serde_json::Value) -> Option<String> {
    value
        .as_str()
        .filter(|v| {
            !v.is_empty()
                && v.len() <= 128
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".+-_".contains(&b))
        })
        .map(str::to_owned)
}
