//! Public feeds only. No automatic redirects, local curl config, credentials, proxy env or shell.
pub mod composer;
pub mod distribution;
pub mod evidence;
pub mod macos;
pub mod packages;
pub mod registry;
pub mod runtime;

use stacklens_app::catalog::{Download, Feed, SyncError};
use std::io::Read;
use std::process::{Command, Stdio};

pub struct PublicDownload;

impl Download for PublicDownload {
    fn get(&self, url: &'static str, limit: usize) -> Result<Vec<u8>, SyncError> {
        transfer(url, "=https", limit)
    }
}

fn transfer(url: &str, protocol: &str, limit: usize) -> Result<Vec<u8>, SyncError> {
    request(url, protocol, limit, url == evidence::EpssFeed::URL)
}

fn request(
    url: &str,
    protocol: &str,
    limit: usize,
    allow_daily: bool,
) -> Result<Vec<u8>, SyncError> {
    let mut child = Command::new("/usr/bin/curl")
        .env_clear()
        .args([
            "--disable",
            "--silent",
            "--proto",
            protocol,
            "--connect-timeout",
            "8",
            "--max-time",
            if limit > stacklens_app::catalog::LIMIT {
                "180"
            } else {
                "25"
            },
            "--user-agent",
            "StackLens/0.1",
            "--write-out",
            if allow_daily {
                "%{redirect_url}%{http_code}"
            } else {
                "%{http_code}"
            },
            "--url",
            url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| SyncError::Transport)?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .expect("piped output")
        .take(limit as u64 + 4)
        .read_to_end(&mut bytes);
    if bytes.len() > limit + 3 || read.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|_| SyncError::Transport)?;
    if bytes.len() > limit + 3 {
        return Err(SyncError::TooLarge);
    }
    if allow_daily && read.is_ok() && status.success() && bytes.ends_with(b"302") {
        let target =
            std::str::from_utf8(&bytes[..bytes.len() - 3]).map_err(|_| SyncError::Transport)?;
        if evidence::daily_url(target) {
            return request(target, "=https", limit, false);
        }
    }
    if read.is_err() || !status.success() || !bytes.ends_with(b"200") {
        return Err(SyncError::Transport);
    }
    bytes.truncate(bytes.len() - 3);
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sqlite::SqliteLog;
    use stacklens_app::catalog::{Feed, refresh};
    use std::{io::Write, net::TcpListener, thread};

    #[test]
    fn only_the_fixed_public_request_reaches_the_server() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap();
        let thread = thread::spawn(move || {
            let mut requests = vec![];
            for _ in 0..2 {
                let (mut stream, _) = server.accept().unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    stream.read_exact(&mut byte).unwrap();
                    request.push(byte[0]);
                    assert!(request.len() < 4096);
                }
                requests.push(String::from_utf8(request).unwrap());
                stream
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]",
                    )
                    .unwrap();
            }
            requests
        });
        struct Local(String);
        impl Download for Local {
            fn get(&self, url: &'static str, limit: usize) -> Result<Vec<u8>, SyncError> {
                assert_eq!(url, composer::ComposerFeed::URL);
                let path = url.strip_prefix("https://api.github.com").unwrap();
                transfer(&format!("http://{}{path}", self.0), "=http", limit)
            }
        }
        use stacklens_app::{
            Inventory,
            collection::{Collection, Observations},
            history::ScanLog,
        };
        use stacklens_domain::asset::{Asset, Installation};
        for version in ["1.2.3", "4.5.6"] {
            let file = tempfile::NamedTempFile::new().unwrap();
            let mut log = SqliteLog::open(file.path()).unwrap();
            let asset = Asset {
                name: "private-package".into(),
                path: format!("/Users/private/{version}"),
                version: Some(version.into()),
                installation: Installation::Manual,
                evidence: "secret".into(),
                preferred: false,
                aliases: vec![],
            };
            log.append(
                "fixture",
                1,
                Inventory::Unsupported,
                &[Collection {
                    source: "manual/composer".into(),
                    observations: Observations {
                        assets: vec![asset],
                        ..Default::default()
                    },
                }],
            )
            .unwrap();
            refresh::<composer::ComposerFeed>(&Local(address.to_string()), &mut log, 2).unwrap();
        }
        let requests = thread.join().unwrap();
        assert_eq!(requests[0], requests[1]);
        assert!(
            requests[0].starts_with(
                "GET /repos/composer/composer/security-advisories?per_page=100 HTTP/1.1"
            )
        );
        for secret in [
            "private",
            "1.2.3",
            "4.5.6",
            "secret",
            "Authorization",
            "Cookie",
            "Content-Length",
        ] {
            assert!(!requests[0].contains(secret));
        }
    }
}

#[test]
#[ignore = "manual smoke test of public endpoints, requires network"]
fn check_live_feeds() {
    use stacklens_app::catalog::{Feed, LIMIT};
    fn check<F: Feed>() {
        let bytes = PublicDownload.get(F::URL, LIMIT).expect(F::ID);
        F::decode(&bytes).expect(F::ID);
        eprintln!("Validated {} bytes from {}", bytes.len(), F::ID);
    }
    check::<composer::ComposerFeed>();
    check::<distribution::BrewFeed>();
    check::<distribution::PharFeed>();
    check::<runtime::PhpFeed>();
    check::<runtime::NodeFeed>();
    check::<macos::MacFeed>();
    check::<evidence::EpssFeed>();
    check::<evidence::KevFeed>();
}
