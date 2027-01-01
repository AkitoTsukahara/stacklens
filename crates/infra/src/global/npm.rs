use super::{extra_roots, scan_roots, version};
use crate::metadata::{directory, entries, gap, json};
use stacklens_app::collection::{Collector, Failure, NPM_GLOBAL, Observations};
use stacklens_domain::asset::{Asset, Installation, Manager};
use std::{env, path::Path};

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
        let mut observations = scan_roots(roots, inspect);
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
