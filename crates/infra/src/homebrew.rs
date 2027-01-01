//! Read local Homebrew receipts without starting brew, PHP or Composer.

use stacklens_app::collection::{Collector, Failure, Gap, Observations};
use stacklens_domain::asset::{Asset, Installation};
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::Path;

pub struct HomebrewComposer;

impl Collector for HomebrewComposer {
    fn source(&self) -> &str {
        "homebrew/composer"
    }

    fn collect(&self) -> Observations {
        collect_prefixes(&[Path::new("/opt/homebrew"), Path::new("/usr/local")])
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
    let mut bytes = Vec::new();
    fs::File::open(receipt)
        .and_then(|file| file.take(MAX_RECEIPT + 1).read_to_end(&mut bytes))
        .map_err(|_| Failure::Unreadable)?;
    if bytes.len() as u64 > MAX_RECEIPT {
        return Err(Failure::LimitExceeded);
    }
    let data: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| Failure::InvalidMetadata)?;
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
    if version != upstream
        || version.split('.').count() != 3
        || version
            .split('.')
            .any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()))
    {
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
        aliases,
        version: Some(version.to_owned()),
        evidence: format!("homebrew/core/composer {dir} · INSTALL_RECEIPT.json"),
    })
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
}
