//! Read only the native PHAR manifest and the uncompressed Composer version declaration.
//! Never deserialize PHP metadata, extract files, or invoke the stub.

use stacklens_app::collection::{Collector, Failure, Gap, Observations};
use stacklens_domain::asset::{Asset, Installation};
use std::env;
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

const MAX_FILE: u64 = 16 * 1024 * 1024;
const MAX_CANDIDATES: usize = 256;
const HALT: &[u8] = b"__HALT_COMPILER();";
const CLASS: &[u8] = b"src/Composer/Composer.php";

pub struct ComposerPhars;

impl Collector for ComposerPhars {
    fn source(&self) -> &str {
        "manual/composer"
    }

    fn collect(&self) -> Observations {
        let path = env::var_os("PATH").unwrap_or_default();
        let files = env::var_os("STACKLENS_COMPOSER_PATHS").unwrap_or_default();
        let explicit = env::split_paths(&files).filter(|p| !p.as_os_str().is_empty());
        let candidates = env::split_paths(&path)
            .filter(|p| p.is_absolute())
            .flat_map(|p| [p.join("composer"), p.join("composer.phar")]);
        let mut results = discover(
            explicit
                .map(|path| (path, true))
                .chain(candidates.map(|path| (path, false))),
        );
        super::path::annotate(&mut results.assets);
        results
    }
}

fn discover(paths: impl Iterator<Item = (PathBuf, bool)>) -> Observations {
    let mut results = Observations::default();
    for (index, (path, explicit)) in paths.enumerate() {
        let mut gap = |reason| {
            results.gaps.push(Gap {
                path: path.to_string_lossy().into_owned(),
                reason,
            })
        };
        if index >= MAX_CANDIDATES {
            gap(Failure::LimitExceeded);
            break;
        }
        if !path.is_absolute() || path.to_str().is_none() {
            gap(Failure::UnsupportedFormat);
            continue;
        }
        match fs::symlink_metadata(&path) {
            Err(e) if !explicit && e.kind() == ErrorKind::NotFound => continue,
            Err(_) => {
                gap(Failure::Unreadable);
                continue;
            }
            Ok(_) => {}
        }
        let Ok(target) = path.canonicalize() else {
            gap(Failure::BrokenLink);
            continue;
        };
        if ["/opt/homebrew/Cellar", "/usr/local/Cellar"]
            .iter()
            .any(|root| target.starts_with(root))
        {
            continue;
        }
        let Some(real) = target.to_str() else {
            gap(Failure::UnsupportedFormat);
            continue;
        };
        let alias = path.to_string_lossy().into_owned();
        if let Some(asset) = results.assets.iter_mut().find(|a| a.path == real) {
            if path != target && !asset.aliases.contains(&alias) {
                asset.aliases.push(alias);
            }
            continue;
        }
        match inspect(&target) {
            Ok(version) => results.assets.push(Asset {
                name: "composer".into(),
                installation: Installation::Manual,
                path: real.into(),
                preferred: false,
                aliases: if path == target { vec![] } else { vec![alias] },
                version,
                evidence: "composer.phar · bin/composer · src/Composer/Composer.php".into(),
            }),
            Err(reason) => gap(reason),
        }
    }
    results
}

fn inspect(path: &Path) -> Result<Option<String>, Failure> {
    let meta = path.symlink_metadata().map_err(|_| Failure::Unreadable)?;
    if !meta.is_file() {
        return Err(Failure::UnsupportedFormat);
    }
    if meta.len() > MAX_FILE {
        return Err(Failure::LimitExceeded);
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(MAX_FILE + 1).read_to_end(&mut bytes))
        .map_err(|_| Failure::Unreadable)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(Failure::LimitExceeded);
    }
    parse(&bytes)
}

fn take<'a>(input: &mut &'a [u8], length: usize) -> Result<&'a [u8], Failure> {
    let (head, tail) = input
        .split_at_checked(length)
        .ok_or(Failure::InvalidMetadata)?;
    *input = tail;
    Ok(head)
}

fn number(input: &mut &[u8]) -> Result<usize, Failure> {
    let bytes = take(input, 4)?
        .try_into()
        .map_err(|_| Failure::InvalidMetadata)?;
    Ok(u32::from_le_bytes(bytes) as usize)
}

fn field<'a>(input: &mut &'a [u8]) -> Result<&'a [u8], Failure> {
    let length = number(input)?;
    take(input, length)
}

fn parse(bytes: &[u8]) -> Result<Option<String>, Failure> {
    let offset = bytes
        .windows(HALT.len())
        .take(64 * 1024)
        .position(|w| w == HALT)
        .ok_or(Failure::UnsupportedFormat)?;
    let tail = &bytes[offset + HALT.len()..];
    let mut data = tail
        .strip_prefix(b" ?>\r\n")
        .or_else(|| tail.strip_prefix(b" ?>\n"))
        .ok_or(Failure::UnsupportedFormat)?;
    let mut manifest = field(&mut data)?;
    if manifest.len() > 1024 * 1024 {
        return Err(Failure::LimitExceeded);
    }
    let count = number(&mut manifest)?;
    take(&mut manifest, 6)?; // API version and global flags
    if field(&mut manifest)? != b"composer.phar" {
        return Err(Failure::UnsupportedFormat);
    }
    field(&mut manifest)?; // Opaque, potentially unsafe serialized PHP metadata.
    let mut has_cli = false;
    let mut class = None;
    for _ in 0..count {
        let name = field(&mut manifest)?;
        let size = number(&mut manifest)?;
        take(&mut manifest, 4)?; // timestamp
        let stored = number(&mut manifest)?;
        take(&mut manifest, 4)?; // CRC
        let flags = number(&mut manifest)?;
        field(&mut manifest)?;
        let contents = take(&mut data, stored)?;
        if name == b"bin/composer" {
            has_cli = true;
        }
        if name == CLASS {
            if class.is_some() {
                return Err(Failure::InvalidMetadata);
            }
            if flags & 0x3000 != 0 {
                return Err(Failure::UnsupportedFormat);
            }
            if stored != size {
                return Err(Failure::InvalidMetadata);
            }
            class = Some(contents);
        }
    }
    if !manifest.is_empty() {
        return Err(Failure::InvalidMetadata);
    }
    if !has_cli {
        return Err(Failure::UnsupportedFormat);
    }
    let class = std::str::from_utf8(class.ok_or(Failure::UnsupportedFormat)?)
        .map_err(|_| Failure::InvalidMetadata)?;
    // Only a single literal, stable release is evidence of a version.
    let mut declarations = class.lines().filter_map(|line| {
        let line = line.trim();
        line.strip_prefix("public ")
            .unwrap_or(line)
            .strip_prefix("const VERSION = ")
    });
    let version = declarations
        .next()
        .and_then(|s| s.strip_prefix('\'')?.strip_suffix("';"))
        .filter(|v| super::stable_composer_version(v));
    Ok(if declarations.next().is_none() {
        version.map(str::to_owned)
    } else {
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blob(out: &mut Vec<u8>, bytes: &[u8]) {
        out.extend((bytes.len() as u32).to_le_bytes());
        out.extend(bytes);
    }

    fn fixture(class: &[u8]) -> Vec<u8> {
        let mut manifest = 2u32.to_le_bytes().to_vec();
        manifest.extend([0x11, 0, 0, 0, 0, 0]);
        blob(&mut manifest, b"composer.phar");
        blob(&mut manifest, b"");
        let mut data = Vec::new();
        for (name, body) in [
            (
                b"bin/composer".as_slice(),
                b"const VERSION = '9.9.9';".as_slice(),
            ),
            (CLASS, class),
        ] {
            blob(&mut manifest, name);
            let size = body.len() as u32;
            for n in [size, 0, size, 0, 0, 0] {
                manifest.extend(n.to_le_bytes());
            }
            data.extend_from_slice(body);
        }
        let mut file = b"<?php __HALT_COMPILER(); ?>\r\n".to_vec();
        blob(&mut file, &manifest);
        file.extend(data);
        file
    }

    #[test]
    fn uses_only_the_class_entry_and_a_single_stable_literal() {
        assert_eq!(
            parse(&fixture(b"public const VERSION = '2.8.1';")),
            Ok(Some("2.8.1".into()))
        );
        for class in [
            "",
            "// const VERSION = '2.0.0';",
            "const VERSION = 'dev';",
            "const VERSION = '2.0.0';\nconst VERSION = '2.0.1';",
        ] {
            assert_eq!(parse(&fixture(class.as_bytes())), Ok(None));
        }
        assert_eq!(
            parse(b"const VERSION = '2.8.1';"),
            Err(Failure::UnsupportedFormat)
        );
    }

    #[test]
    fn rejects_every_truncation_and_inconsistent_lengths() {
        let mut bytes = fixture(b"const VERSION = '2.8.1';");
        for end in 0..bytes.len() {
            assert!(parse(&bytes[..end]).is_err());
        }
        let start = bytes.windows(CLASS.len()).position(|w| w == CLASS).unwrap() + CLASS.len();
        bytes[start + 8..start + 12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(parse(&bytes), Err(Failure::InvalidMetadata));
    }

    #[cfg(unix)]
    #[test]
    fn skips_missing_candidates_and_never_executes_files() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let file = |name| dir.path().join(name);
        let marker = file("executed");
        fs::write(
            file("composer"),
            format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
        )
        .unwrap();
        fs::set_permissions(file("composer"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(file("actual"), fixture(b"const VERSION = '2.8.1';")).unwrap();
        fs::File::create(file("large"))
            .unwrap()
            .set_len(MAX_FILE + 1)
            .unwrap();
        symlink(file("actual"), file("composer.phar")).unwrap();
        symlink(file("absent"), file("broken")).unwrap();
        let candidates = [
            ("missing", false),
            ("explicit", true),
            ("composer", false),
            ("broken", true),
            ("large", true),
            ("actual", true),
            ("composer.phar", false),
        ];
        let result = discover(
            candidates
                .into_iter()
                .map(|(name, explicit)| (file(name), explicit)),
        );
        assert!(!marker.exists());
        assert_eq!(result.assets.len(), 1);
        assert_eq!(result.assets[0].version.as_deref(), Some("2.8.1"));
        assert!(
            result.assets[0]
                .aliases
                .contains(&file("composer.phar").to_string_lossy().to_string())
        );
        assert_eq!(
            result.gaps.iter().map(|g| g.reason).collect::<Vec<_>>(),
            [
                Failure::Unreadable,
                Failure::UnsupportedFormat,
                Failure::BrokenLink,
                Failure::LimitExceeded
            ]
        );
    }
}
