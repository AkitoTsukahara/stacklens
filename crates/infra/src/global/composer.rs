use super::{extra_roots, scan_roots, version};
use crate::metadata::{directory, gap, json};
use stacklens_app::collection::{COMPOSER_GLOBAL, Collector, Failure, Observations};
use stacklens_domain::asset::{Asset, Installation, Manager};
use std::{
    env,
    path::{Path, PathBuf},
};

pub struct ComposerGlobals;

impl Collector for ComposerGlobals {
    fn source(&self) -> &str {
        COMPOSER_GLOBAL
    }

    fn collect(&self) -> Observations {
        let mut roots = extra_roots("STACKLENS_COMPOSER_HOMES");
        if let Some(path) = env::var_os("COMPOSER_HOME") {
            roots.push(path.into());
        }
        if let Some(path) = env::var_os("XDG_CONFIG_HOME") {
            roots.push(PathBuf::from(path).join("composer"));
        }
        if let Some(path) = env::var_os("HOME") {
            let home = PathBuf::from(path);
            roots.extend([home.join(".composer"), home.join(".config/composer")]);
        }
        scan_roots(roots, inspect)
    }
}

fn inspect(root: &Path, out: &mut Observations) {
    let vendor = root.join("vendor");
    match directory(&vendor) {
        Ok(false) => return,
        Err(e) => return gap(out, &vendor, e),
        Ok(true) => (),
    }
    let metadata = vendor.join("composer");
    if !matches!(directory(&metadata), Ok(true)) {
        return gap(out, &metadata, Failure::Unreadable);
    }
    let file = metadata.join("installed.json");
    let data = match json(&file, 8 * 1024 * 1024) {
        Ok(data) => data,
        Err(e) => return gap(out, &file, e),
    };
    // Composer 1 stores an array. Composer 2 wraps it in an object.
    let Some(packages) = data.as_array().or_else(|| data["packages"].as_array()) else {
        return gap(out, &file, Failure::InvalidMetadata);
    };
    let mut malformed = false;
    for item in packages.iter().take(8192) {
        let Some(name) = item["name"]
            .as_str()
            .filter(|s| Manager::Composer.valid_name(s))
        else {
            malformed = true;
            continue;
        };
        // install-path, repository URLs and arbitrary plugin metadata are untrusted.
        out.assets.push(Asset {
            name: name.into(),
            installation: Installation::Global {
                manager: Manager::Composer,
                environment: root.to_string_lossy().into_owned(),
            },
            path: file.to_string_lossy().into_owned(),
            aliases: vec![],
            preferred: false,
            version: version(&item["version"]),
            evidence: "vendor/composer/installed.json".into(),
        });
    }
    if malformed {
        gap(out, &file, Failure::InvalidMetadata);
    }
    if packages.len() > 8192 {
        gap(out, &file, Failure::LimitExceeded);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn fixture(root: &Path, data: &str) {
        let dir = root.join("vendor/composer");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("installed.json"), data).unwrap();
    }

    #[test]
    fn separates_homes_and_keeps_only_package_fields() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        fixture(
            &a,
            r#"{"packages":[{"name":"vendor/tool","version":"1.2.3","dist":{"url":"https://secret@example.org"},"install-path":"../../secret"},{"name":"vendor/lib"}]}"#,
        );
        fixture(&b, r#"[{"name":"vendor/tool","version":"2.0.0"}]"#);
        fs::write(a.join("auth.json"), "secret").unwrap();
        let result = scan_roots(vec![a.clone(), b, a], inspect);
        assert!(result.gaps.is_empty());
        assert_eq!(result.checked_environments.len(), 2);
        assert_eq!(result.assets.len(), 3);
        assert_eq!(result.assets[1].version, None);
        assert_ne!(result.assets[0].installation, result.assets[2].installation);
        assert!(!format!("{result:?}").contains("secret"));
    }

    #[test]
    fn empty_home_and_invalid_metadata_have_different_coverage() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let scan = || scan_roots(vec![root.clone()], inspect);
        assert_eq!(scan().checked_environments.len(), 1);
        for bad in ["{", r#"{"packages":null}"#, r#"[{"name":"../other"}]"#] {
            fixture(&root, bad);
            let out = scan();
            assert!(out.assets.is_empty());
            assert!(out.checked_environments.is_empty());
            assert_eq!(out.gaps[0].reason, Failure::InvalidMetadata);
        }
    }
}
