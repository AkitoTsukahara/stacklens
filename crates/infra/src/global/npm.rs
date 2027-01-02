use super::{extra_roots, scan_roots, version};
use crate::metadata::{directory, entries, gap, json};
use stacklens_app::collection::{Collector, Failure, NPM_GLOBAL, Observations};
use stacklens_domain::asset::{Asset, Installation, Manager};
use std::{
    env,
    path::{Path, PathBuf},
};

pub struct NpmGlobals;

impl Collector for NpmGlobals {
    fn source(&self) -> &str {
        NPM_GLOBAL
    }

    fn collect(&self) -> Observations {
        let mut roots = extra_roots("STACKLENS_NPM_PREFIXES");
        for key in ["NPM_CONFIG_PREFIX", "npm_config_prefix"] {
            if let Some(path) = env::var_os(key) {
                roots.push(path.into());
            }
        }
        roots.extend(["/opt/homebrew".into(), "/usr/local".into()]);
        let nvm = crate::projects::tools::nvm_prefixes();
        if let Ok(prefixes) = &nvm {
            roots.extend(prefixes.iter().cloned());
        }
        let home = env::var_os("HOME").map(PathBuf::from);
        let mut observations = with_nodebrew(roots, home.as_deref());
        if nvm.is_err() {
            gap(
                &mut observations,
                Path::new("~/.nvm/versions/node"),
                Failure::Unreadable,
            )
        }
        observations
    }
}

// Only inspect version directories. "current" is a mutable alias, not a separate installation.
fn with_nodebrew(mut roots: Vec<PathBuf>, home: Option<&Path>) -> Observations {
    let mut discovery = Observations::default();
    if let Some(home) = home.filter(|p| p.is_absolute()) {
        let base = home.join(".nodebrew");
        let versions = base.join("node");
        if [base, versions.clone()].iter().all(|p| match directory(p) {
            Ok(found) => found,
            Err(e) => {
                gap(&mut discovery, p, e);
                false
            }
        }) {
            for prefix in entries(&mut discovery, &versions, 256) {
                let Some(name) = prefix
                    .file_name()
                    .and_then(|v| v.to_str())
                    .and_then(|v| v.strip_prefix('v'))
                else {
                    continue;
                };
                if stacklens_domain::packages::stable(Manager::Npm, name).is_none() {
                    continue;
                }
                match node_installation(&prefix) {
                    Ok(()) => roots.push(prefix),
                    Err(e) => gap(&mut discovery, &prefix, e),
                }
            }
        }
    }
    let mut result = scan_roots(roots, inspect);
    result.gaps.extend(discovery.gaps);
    result
}

fn node_installation(prefix: &Path) -> Result<(), Failure> {
    if !directory(prefix)? || !directory(&prefix.join("bin"))? {
        return Err(Failure::InvalidMetadata);
    }
    let node = prefix
        .join("bin/node")
        .symlink_metadata()
        .map_err(|_| Failure::Unreadable)?;
    if !node.is_file() {
        return Err(Failure::UnsupportedFormat);
    }
    Ok(())
}

fn inspect(prefix: &Path, out: &mut Observations) {
    let modules = prefix.join("lib/node_modules");
    for dir in [&prefix.join("lib"), &modules] {
        match directory(dir) {
            Ok(false) => return,
            Ok(true) => (),
            Err(e) => return gap(out, dir, e),
        }
    }
    const MAX_ENTRIES: usize = 4096;
    let top = entries(out, &modules, MAX_ENTRIES);
    let mut remaining = MAX_ENTRIES - top.len();
    for path in top {
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            gap(out, &path, Failure::UnsupportedFormat);
            continue;
        };
        // npm itself is a tool, not an independent global package.
        if name == "npm" || name.starts_with('.') {
            continue;
        }
        if name.starts_with('@') {
            if !matches!(directory(&path), Ok(true)) {
                gap(out, &path, Failure::UnsupportedFormat);
                continue;
            }
            let children = entries(out, &path, remaining);
            remaining -= children.len();
            for child in children {
                let Some(part) = child.file_name().and_then(|s| s.to_str()) else {
                    gap(out, &child, Failure::UnsupportedFormat);
                    continue;
                };
                if !part.starts_with('.') {
                    package(prefix, &child, &format!("{name}/{part}"), out);
                }
            }
        } else {
            package(prefix, &path, name, out);
        }
    }
}

fn package(prefix: &Path, path: &Path, name: &str, out: &mut Observations) {
    if !matches!(directory(path), Ok(true)) {
        return gap(out, path, Failure::UnsupportedFormat);
    }
    let file = path.join("package.json");
    let data = match json(&file, 1024 * 1024) {
        Ok(data) => data,
        Err(e) => return gap(out, &file, e),
    };
    if !Manager::Npm.valid_name(name) || data["name"] != name {
        return gap(out, &file, Failure::InvalidMetadata);
    }
    out.assets.push(Asset {
        name: name.into(),
        installation: Installation::Global {
            manager: Manager::Npm,
            environment: prefix.to_string_lossy().into_owned(),
        },
        path: path.to_string_lossy().into_owned(),
        version: version(&data["version"]),
        aliases: vec![],
        preferred: false,
        evidence: "lib/node_modules · package.json".into(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn fixture(prefix: &Path, name: &str) {
        let path = prefix.join("lib/node_modules").join(name);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("package.json"),serde_json::json!({
            "name":name,"version":"1.2.3","scripts":{"install":"touch secret"},"_resolved":"https://secret@example.org"
        }).to_string()).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn nodebrew_versions_are_distinct_without_following_aliases_or_executing_node() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let root = home.join(".nodebrew/node");
        let a = root.join("v20.1.0");
        let b = root.join("v22.0.0");
        for dir in [&a, &b, &root.join("other")] {
            fixture(dir, "demo-cli");
            fs::create_dir_all(dir.join("bin")).unwrap();
            fs::write(dir.join("bin/node"), "not an executable").unwrap();
        }
        symlink(&a, home.join(".nodebrew/current")).unwrap();
        let clean = with_nodebrew(vec![a.clone()], Some(home));
        assert_eq!(clean.assets.len(), 2);
        assert_ne!(clean.assets[0].installation, clean.assets[1].installation);
        assert!(clean.gaps.is_empty());
        symlink(&a, root.join("v19.0.0")).unwrap();
        fs::create_dir(root.join("v18.0.0")).unwrap();
        symlink(a.join("bin"), root.join("v18.0.0/bin")).unwrap();
        fs::create_dir_all(root.join("v16.0.0/bin")).unwrap();
        symlink(a.join("bin/node"), root.join("v16.0.0/bin/node")).unwrap();
        let partial = with_nodebrew(vec![], Some(home));
        assert_eq!(partial.assets.len(), 2);
        assert_eq!(partial.gaps.len(), 3);
    }

    #[test]
    fn nodebrew_is_bounded_and_optional() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        assert_eq!(with_nodebrew(vec![], Some(home)), Observations::default());
        let root = home.join(".nodebrew/node");
        fs::create_dir_all(&root).unwrap();
        for i in 0..257 {
            fs::create_dir(root.join(i.to_string())).unwrap();
        }
        assert_eq!(
            with_nodebrew(vec![], Some(home)).gaps[0].reason,
            Failure::LimitExceeded
        );
    }

    #[test]
    fn scans_one_level_per_prefix_and_ignores_npm_itself() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        for name in ["npm", "@scope/cli", "tool", "tool/node_modules/dep"] {
            fixture(&a, name);
        }
        fixture(&b, "tool");
        fs::write(
            a.join(".npmrc"),
            "//registry.example.org/:_authToken=secret",
        )
        .unwrap();
        let out = scan_roots(vec![a, b], inspect);
        assert!(out.gaps.is_empty());
        assert_eq!(out.checked_environments.len(), 2);
        assert_eq!(
            out.assets
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>(),
            ["@scope/cli", "tool", "tool"]
        );
        assert_ne!(out.assets[1].installation, out.assets[2].installation);
        assert!(!format!("{out:?}").contains("secret"));
    }

    #[cfg(unix)]
    #[test]
    fn skips_link_cycles_and_malformed_files_without_losing_valid_packages() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fixture(root, "good");
        fixture(root, "bad");
        fixture(root, "wrong");
        let modules = root.join("lib/node_modules");
        fs::write(modules.join("bad/package.json"), "{").unwrap();
        fs::write(modules.join("wrong/package.json"), r#"{"name":"another"}"#).unwrap();
        symlink("loop", modules.join("loop")).unwrap();
        symlink(&modules, modules.join("@scope")).unwrap();
        let out = scan_roots(vec![root.into()], inspect);
        assert_eq!(out.assets.len(), 1);
        assert_eq!(out.assets[0].name, "good");
        assert_eq!(out.gaps.len(), 4);
        assert!(out.checked_environments.is_empty());
    }
}
