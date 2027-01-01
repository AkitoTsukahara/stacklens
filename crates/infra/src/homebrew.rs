//! Read local Homebrew receipts without starting brew, PHP or Composer.

use crate::metadata::{directory, entries, gap, json};
use stacklens_app::collection::{Collector, Failure, Gap, Observations};
use stacklens_domain::asset::{Asset, Installation};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

pub struct HomebrewComposer;

impl Collector for HomebrewComposer {
    fn source(&self) -> &str {
        "homebrew/composer"
    }

    fn collect(&self) -> Observations {
        let mut results = collect_prefixes(&[Path::new("/opt/homebrew"), Path::new("/usr/local")]);
        super::path::annotate(&mut results.assets);
        results
    }
}

fn collect_prefixes(prefixes: &[&Path]) -> Observations {
    let mut results = Observations::default();
    'prefix: for prefix in prefixes {
        let rack = prefix.join("Cellar/composer");
        let gap = |path: &Path, reason| Gap {
            path: path.to_string_lossy().into_owned(),
            reason,
        };
        for path in [prefix.to_path_buf(), prefix.join("Cellar"), rack.clone()] {
            match path.symlink_metadata() {
                Ok(meta) if meta.is_dir() => (),
                Err(error) if error.kind() == ErrorKind::NotFound => continue 'prefix,
                other => {
                    let reason = if other.is_ok() {
                        Failure::UnsupportedFormat
                    } else {
                        Failure::Unreadable
                    };
                    results.gaps.push(gap(&path, reason));
                    continue 'prefix;
                }
            }
        }
        let entries = match fs::read_dir(&rack) {
            Ok(entries) => entries,
            Err(_) => {
                results.gaps.push(gap(&rack, Failure::Unreadable));
                continue;
            }
        };
        for entry in entries {
            let Ok(entry) = entry else {
                results.gaps.push(gap(&rack, Failure::Unreadable));
                continue;
            };
            let keg = entry.path();
            match inspect(prefix, &keg) {
                Ok(asset) => results.assets.push(asset),
                Err(reason) => results.gaps.push(gap(&keg, reason)),
            }
        }
    }
    results.assets.sort_by(|a, b| a.path.cmp(&b.path));
    results
}

fn inspect(prefix: &Path, keg: &Path) -> Result<Asset, Failure> {
    const MAX_RECEIPT: u64 = 1024 * 1024;
    let receipt = keg.join("INSTALL_RECEIPT.json");
    let binary = keg.join("bin/composer");
    // Only inspect regular files within the expected keg, never a linked receipt or device.
    for dir in [keg, &keg.join("bin")] {
        if !dir
            .symlink_metadata()
            .map_err(|_| Failure::Unreadable)?
            .is_dir()
        {
            return Err(Failure::InvalidMetadata);
        }
    }
    for file in [&receipt, &binary] {
        if !file
            .symlink_metadata()
            .map_err(|_| Failure::Unreadable)?
            .is_file()
        {
            return Err(Failure::InvalidMetadata);
        }
    }
    let data = json(&receipt, MAX_RECEIPT)?;
    let source = &data["source"];
    if source["tap"] != "homebrew/core" || source["spec"] != "stable" {
        return Err(Failure::UnsupportedFormat);
    }
    let version = source["versions"]["stable"]
        .as_str()
        .ok_or(Failure::InvalidMetadata)?;
    let dir = keg
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(Failure::InvalidMetadata)?;
    // The optional _N keg revision belongs to the formula, not to upstream Composer.
    let upstream = dir
        .rsplit_once('_')
        .filter(|(_, rev)| !rev.is_empty() && rev.bytes().all(|b| b.is_ascii_digit()))
        .map_or(dir, |(base, _)| base);
    if version != upstream || !super::numeric_triplet(version) {
        return Err(Failure::InvalidMetadata);
    }
    let alias = prefix.join("bin/composer");
    let mut aliases = Vec::new();
    let path = binary.canonicalize().map_err(|_| Failure::Unreadable)?;
    if alias.canonicalize().is_ok_and(|target| target == path) {
        aliases.push(alias.to_string_lossy().into_owned());
    }
    Ok(Asset {
        name: "composer".into(),
        installation: Installation::Homebrew {
            prefix: prefix.to_string_lossy().into_owned(),
            formula: "composer".into(),
        },
        path: path.to_str().ok_or(Failure::InvalidMetadata)?.to_owned(),
        preferred: false,
        aliases,
        version: Some(version.to_owned()),
        evidence: format!("homebrew/core/composer {dir} · INSTALL_RECEIPT.json"),
    })
}

pub struct Formulae;

impl Collector for Formulae {
    fn source(&self) -> &str {
        stacklens_app::collection::FORMULAE
    }

    fn collect(&self) -> Observations {
        formulae(&[Path::new("/opt/homebrew"), Path::new("/usr/local")])
    }
}

fn formulae(prefixes: &[&Path]) -> Observations {
    let mut out = Observations::default();
    'prefix: for &prefix in prefixes {
        let cellar = prefix.join("Cellar");
        for path in [prefix, cellar.as_path()] {
            match directory(path) {
                Ok(true) => (),
                Ok(false) => continue 'prefix,
                Err(e) => {
                    gap(&mut out, path, e);
                    continue 'prefix;
                }
            }
        }
        for rack in entries(&mut out, &cellar, 8192) {
            let Some(formula) = rack.file_name().and_then(|s| s.to_str()) else {
                gap(&mut out, &rack, Failure::UnsupportedFormat);
                continue;
            };
            // The dedicated Composer collector also resolves its executable and aliases.
            if formula == "composer" || formula.starts_with('.') {
                continue;
            }
            if !matches!(directory(&rack), Ok(true)) {
                gap(&mut out, &rack, Failure::UnsupportedFormat);
                continue;
            }
            for keg in entries(&mut out, &rack, 64) {
                match inspect_formula(prefix, formula, &keg) {
                    Err(e) => gap(&mut out, &keg, e),
                    Ok(asset) => {
                        if asset.name == "Node.js" {
                            match bundled_npm(&keg, &asset.installation) {
                                Ok(Some(npm)) => out.assets.push(npm),
                                Ok(None) => (),
                                Err((path, reason)) => gap(&mut out, &path, reason),
                            }
                        }
                        out.assets.push(asset);
                    }
                }
            }
        }
    }
    out
}

fn inspect_formula(prefix: &Path, formula: &str, keg: &Path) -> Result<Asset, Failure> {
    if !directory(keg)? {
        return Err(Failure::Unreadable);
    }
    let data = json(&keg.join("INSTALL_RECEIPT.json"), 1024 * 1024)?;
    let source = &data["source"];
    let tap = source["tap"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(Failure::InvalidMetadata)?;
    if source["spec"] != "stable" {
        return Err(Failure::UnsupportedFormat);
    }
    let version = source["versions"]["stable"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(Failure::InvalidMetadata)?;
    let dir = keg
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or(Failure::InvalidMetadata)?;
    if dir != version
        && !dir
            .strip_prefix(version)
            .and_then(|tail| tail.strip_prefix('_'))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(Failure::InvalidMetadata);
    }
    let base = formula
        .split_once('@')
        .filter(|(_, series)| {
            series
                .split('.')
                .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
        .map_or(formula, |(base, _)| base);
    let name = match (tap, base) {
        ("homebrew/core", "node") => "Node.js",
        ("homebrew/core", "php") => "PHP",
        _ => formula,
    };
    let id = if tap == "homebrew/core" {
        formula.to_owned()
    } else {
        format!("{tap}/{formula}")
    };
    Ok(Asset {
        name: name.into(),
        installation: Installation::Homebrew {
            prefix: prefix.to_string_lossy().into_owned(),
            formula: id,
        },
        path: keg.to_str().ok_or(Failure::InvalidMetadata)?.into(),
        aliases: vec![],
        preferred: false,
        version: Some(version.into()),
        evidence: format!("{tap}/{formula} {dir} · INSTALL_RECEIPT.json"),
    })
}

fn bundled_npm(
    keg: &Path,
    installation: &Installation,
) -> Result<Option<Asset>, (std::path::PathBuf, Failure)> {
    'location: for relative in ["libexec/lib/node_modules/npm", "lib/node_modules/npm"] {
        let mut path = keg.to_path_buf();
        for part in relative.split('/') {
            path.push(part);
            if !directory(&path).map_err(|e| (path.clone(), e))? {
                continue 'location;
            }
        }
        let file = path.join("package.json");
        let pkg = json(&file, 1024 * 1024).map_err(|e| (file.clone(), e))?;
        let Some(version) = pkg["version"]
            .as_str()
            .filter(|v| super::numeric_triplet(v))
        else {
            return Err((file, Failure::InvalidMetadata));
        };
        if pkg["name"] != "npm" {
            return Err((file, Failure::InvalidMetadata));
        }
        return Ok(Some(Asset {
            name: "npm".into(),
            installation: installation.clone(),
            path: path.to_string_lossy().into_owned(),
            aliases: vec![],
            preferred: false,
            version: Some(version.into()),
            evidence: format!("{relative}/package.json"),
        }));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture(prefix: &Path, dir: &str) -> PathBuf {
        let keg = prefix.join("Cellar/composer").join(dir);
        fs::create_dir_all(keg.join("bin")).unwrap();
        fs::write(keg.join("bin/composer"), "not executable").unwrap();
        fs::write(
            keg.join("INSTALL_RECEIPT.json"),
            r#"{"source":{"tap":"homebrew/core","spec":"stable","versions":{"stable":"2.8.1"}}}"#,
        )
        .unwrap();
        keg
    }

    #[test]
    fn records_identical_versions_under_two_prefixes_and_only_matching_aliases() {
        let root = tempfile::tempdir().unwrap();
        let arm = root.path().join("opt/homebrew");
        let intel = root.path().join("usr/local");
        let first = fixture(&arm, "2.8.1_1");
        fixture(&intel, "2.8.1");
        #[cfg(unix)]
        {
            fs::create_dir_all(arm.join("bin")).unwrap();
            std::os::unix::fs::symlink(first.join("bin/composer"), arm.join("bin/composer"))
                .unwrap();
        }
        let results = collect_prefixes(&[&arm, &intel]);
        assert!(results.gaps.is_empty());
        assert_eq!(results.assets.len(), 2);
        let asset = &results.assets[0];
        assert_eq!(asset.version.as_deref(), Some("2.8.1"));
        assert_eq!(
            asset.path,
            first
                .join("bin/composer")
                .canonicalize()
                .unwrap()
                .to_str()
                .unwrap()
        );
        assert_ne!(asset.installation, results.assets[1].installation);
        #[cfg(unix)]
        assert_eq!(asset.aliases, [arm.join("bin/composer").to_str().unwrap()]);
        assert!(results.assets[1].aliases.is_empty());
    }

    #[test]
    fn missing_corrupt_and_inconsistent_receipts_are_not_empty_scans() {
        let root = tempfile::tempdir().unwrap();
        let prefix = root.path();
        assert_eq!(collect_prefixes(&[prefix]), Observations::default());
        fixture(prefix, "2.8.1");
        let missing = fixture(prefix, "2.8.2");
        fs::remove_file(missing.join("INSTALL_RECEIPT.json")).unwrap();
        let bad = fixture(prefix, "2.8.3");
        fs::write(bad.join("INSTALL_RECEIPT.json"), "{").unwrap();
        fixture(prefix, "2.8.4");
        let result = collect_prefixes(&[prefix]);
        assert_eq!(result.assets.len(), 1);
        assert_eq!(result.gaps.len(), 3);
        assert!(
            result
                .gaps
                .iter()
                .any(|gap| gap.reason == Failure::Unreadable)
        );
        assert_eq!(
            result
                .gaps
                .iter()
                .filter(|gap| gap.reason == Failure::InvalidMetadata)
                .count(),
            2
        );
    }

    #[test]
    fn bounds_receipt_size_and_rejects_unsupported_sources() {
        let root = tempfile::tempdir().unwrap();
        let keg = fixture(root.path(), "2.8.1");
        let receipt = keg.join("INSTALL_RECEIPT.json");
        fs::write(&receipt, r#"{"source":{"tap":"other/tap"}}"#).unwrap();
        assert_eq!(inspect(root.path(), &keg), Err(Failure::UnsupportedFormat));
        fs::File::create(&receipt)
            .unwrap()
            .set_len(1024 * 1024 + 1)
            .unwrap();
        assert_eq!(inspect(root.path(), &keg), Err(Failure::LimitExceeded));
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symbolic_links_to_external_receipts() {
        let root = tempfile::tempdir().unwrap();
        let keg = fixture(root.path(), "2.8.1");
        let receipt = keg.join("INSTALL_RECEIPT.json");
        let external = root.path().join("external.json");
        fs::rename(&receipt, &external).unwrap();
        std::os::unix::fs::symlink(external, receipt).unwrap();
        assert_eq!(inspect(root.path(), &keg), Err(Failure::InvalidMetadata));
    }

    fn formula(prefix: &Path, name: &str, version: &str) -> PathBuf {
        let dir = prefix.join("Cellar").join(name).join(version);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("INSTALL_RECEIPT.json"),serde_json::json!({"source":{"tap":"homebrew/core","spec":"stable","versions":{"stable":version}}}).to_string()).unwrap();
        dir
    }

    #[test]
    fn separates_series_and_uses_the_npm_manifest_only() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fixture(root, "2.8.1");
        formula(root, "php", "8.4.0");
        formula(root, "php@8.3", "8.3.1");
        formula(root, "node@22", "22.2.1");
        formula(root, "libfoo", "1.1");
        let node = formula(root, "node", "24.0.0");
        let npm = node.join("libexec/lib/node_modules/npm");
        fs::create_dir_all(&npm).unwrap();
        fs::write(
            npm.join("package.json"),
            r#"{"name":"npm","version":"11.0.1"}"#,
        )
        .unwrap();
        let broken = formula(root, "broken", "1");
        fs::write(broken.join("INSTALL_RECEIPT.json"), "bad").unwrap();
        let result = formulae(&[root]);
        assert_eq!(result.gaps.len(), 1);
        let rows: Vec<_> = result
            .assets
            .iter()
            .map(|a| (a.name.as_str(), a.version.as_deref().unwrap()))
            .collect();
        assert_eq!(
            rows,
            [
                ("libfoo", "1.1"),
                ("npm", "11.0.1"),
                ("Node.js", "24.0.0"),
                ("Node.js", "22.2.1"),
                ("PHP", "8.4.0"),
                ("PHP", "8.3.1")
            ]
        );
        assert_ne!(result.assets[4].installation, result.assets[5].installation);
        fs::write(npm.join("package.json"), r#"{"name":"npm"}"#).unwrap();
        let result = formulae(&[root]);
        assert_eq!(result.gaps.len(), 2);
        assert!(result.assets.iter().all(|a| a.name != "npm"));
        assert_eq!(result.assets.len(), 5);
    }
}
