use stacklens_domain::asset::Asset;
use std::{env, path::PathBuf};

pub(super) fn annotate(assets: &mut [Asset]) {
    if let Some(path) = env::var_os("PATH") {
        inspect(assets, env::split_paths(&path));
    }
}

fn inspect(assets: &mut [Asset], dirs: impl Iterator<Item = PathBuf>) {
    let mut first = true;
    for dir in dirs.take(256) {
        if !dir.is_absolute() {
            // A relative or empty entry could shadow the next executable.
            first = false;
            continue;
        }
        let candidate = dir.join("composer");
        let meta = match candidate.metadata() {
            Ok(meta) if meta.is_file() => meta,
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                first = false;
                continue;
            }
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o111 == 0 {
                continue;
            }
        }
        let preferred = first;
        first = false;
        let Ok(target) = candidate.canonicalize() else {
            continue;
        };
        let Some(alias) = candidate.to_str() else {
            continue;
        };
        for asset in assets
            .iter_mut()
            .filter(|a| target == std::path::Path::new(&a.path))
        {
            asset.preferred |= preferred;
            if alias != asset.path && !asset.aliases.iter().any(|a| a == alias) {
                asset.aliases.push(alias.to_owned());
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use stacklens_domain::asset::Installation;
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn follows_aliases_stops_at_cycles_and_respects_shadowing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let actual = root.join("copy");
        fs::write(&actual, "fixture").unwrap();
        fs::set_permissions(&actual, fs::Permissions::from_mode(0o755)).unwrap();
        let alias = root.join("alias");
        fs::create_dir(&alias).unwrap();
        symlink(&actual, alias.join("composer")).unwrap();
        let mut assets = [Asset {
            name: "composer".into(),
            path: actual.to_str().unwrap().into(),
            aliases: vec![],
            version: None,
            evidence: "test".into(),
            installation: Installation::Manual,
            preferred: false,
        }];
        inspect(&mut assets, [alias.clone(), alias.clone()].into_iter());
        assert!(assets[0].preferred);
        assert_eq!(assets[0].aliases.len(), 1);
        assets[0].preferred = false;
        symlink("composer", root.join("composer")).unwrap();
        inspect(&mut assets, [root.clone(), alias.clone()].into_iter());
        assert!(!assets[0].preferred);
        fs::remove_file(root.join("composer")).unwrap();
        fs::copy(actual, root.join("composer")).unwrap();
        inspect(&mut assets, [root.clone(), alias.clone()].into_iter());
        assert!(!assets[0].preferred);
        // A file without execute bits does not shadow the next executable.
        fs::set_permissions(root.join("composer"), fs::Permissions::from_mode(0o644)).unwrap();
        inspect(&mut assets, [root, alias].into_iter());
        assert!(assets[0].preferred);
    }
}
