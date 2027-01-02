#![forbid(unsafe_code)]
pub mod backup;
pub mod github;
pub mod projects;

pub mod feeds;
pub mod global;
pub mod homebrew;
mod metadata;
mod path;
pub mod phar;
pub mod sqlite;
use stacklens_app::{ReadError, ReleaseSource};
use stacklens_domain::MacOsRelease;

fn numeric_triplet(v: &str) -> bool {
    v.len() <= 64
        && v.split('.').count() == 3
        && v.split('.')
            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

pub struct SystemRelease;

impl ReleaseSource for SystemRelease {
    const NAME: &'static str = "sw_vers";

    fn read(&self) -> Result<MacOsRelease, ReadError> {
        if !cfg!(target_os = "macos") {
            return Err(ReadError::UnsupportedPlatform);
        }
        read_release(|flag| {
            let output = std::process::Command::new("/usr/bin/sw_vers")
                .env_clear()
                .arg(flag)
                .output()
                .map_err(|_| ReadError::CommandFailed)?;
            if !output.status.success() {
                return Err(ReadError::CommandFailed);
            }
            String::from_utf8(output.stdout).map_err(|_| ReadError::InvalidOutput)
        })
    }
}

fn read_release(
    run: impl Fn(&str) -> Result<String, ReadError>,
) -> Result<MacOsRelease, ReadError> {
    MacOsRelease::parse(&run("-productVersion")?, &run("-buildVersion")?)
        .ok_or(ReadError::InvalidOutput)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_fields_and_propagates_errors() {
        let release = read_release(|flag| match flag {
            "-productVersion" => Ok("15.1\n".into()),
            "-buildVersion" => Ok("24B83\n".into()),
            _ => panic!("unexpected flag"),
        })
        .unwrap();
        assert_eq!(release.build(), "24B83");
        assert_eq!(
            read_release(|_| Ok(String::new())),
            Err(ReadError::InvalidOutput)
        );
        assert_eq!(
            read_release(|_| Err(ReadError::CommandFailed)),
            Err(ReadError::CommandFailed)
        );
    }

    #[test]
    fn platform_smoke_test() {
        let result = SystemRelease.read();
        if cfg!(target_os = "macos") {
            assert!(result.is_ok(), "{result:?}");
        } else {
            assert_eq!(result, Err(ReadError::UnsupportedPlatform));
        }
    }
}
