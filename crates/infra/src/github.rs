mod data;
use serde_json::Value;
use stacklens_app::github::{Access, Failure, Result, Slug};
use std::io::{Read, Write};
use std::process::{Command, Stdio};

// Deliberately no Debug, Clone, serialization or persistent credential store.
pub struct GitHub(String);
impl GitHub {
    pub fn new(token: String) -> Result<Self> {
        if !(24..=255).contains(&token.len())
            || !token.starts_with("github_pat_")
            || !token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(Failure::Authentication);
        }
        Ok(Self(token))
    }
}
#[derive(Debug, PartialEq, Eq)]
enum Next {
    After(String),
    Page(u32),
}
struct Response {
    next: Option<Next>,
    body: Value,
}
trait ReadApi {
    fn get(&self, repo: &Slug, suffix: &str) -> Result<Response>;
}
impl ReadApi for GitHub {
    fn get(&self, repo: &Slug, suffix: &str) -> Result<Response> {
        let url = format!("https://api.github.com/repos/{}{suffix}", repo.name());
        const MAX: usize = 16 * 1024 * 1024;
        let mut child = Command::new("/usr/bin/curl")
            .env_clear()
            .args([
                "--disable",
                "--silent",
                "--proto",
                "=https",
                "--connect-timeout",
                "8",
                "--max-time",
                "30",
                "--user-agent",
                "StackLens/0.1",
                "--header",
                "Accept: application/vnd.github+json",
                "--include",
                "--globoff",
                "--url",
                &url,
                "--config",
                "-",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Failure::Transport)?;
        let written = writeln!(
            child.stdin.take().expect("piped"),
            "header = \"Authorization: Bearer {}\"",
            self.0
        );
        let mut bytes = Vec::new();
        let read = child
            .stdout
            .take()
            .expect("piped")
            .take(MAX as u64 + 1)
            .read_to_end(&mut bytes);
        if read.is_err() || bytes.len() > MAX {
            let _ = child.kill();
        }
        let status = child.wait().map_err(|_| Failure::Transport)?;
        if bytes.len() > MAX {
            return Err(Failure::Limit);
        }
        if written.is_err() || read.is_err() || !status.success() {
            return Err(Failure::Transport);
        }
        parse_response(&bytes)
    }
}
fn parse_response(bytes: &[u8]) -> Result<Response> {
    let end = bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or(Failure::Transport)?;
    let headers = std::str::from_utf8(&bytes[..end]).map_err(|_| Failure::Invalid)?;
    let body = &bytes[end + 4..];
    match headers.split_ascii_whitespace().nth(1) {
        Some("200") => Ok(Response {
            next: data::next(headers)?,
            body: serde_json::from_slice(body).map_err(|_| Failure::Invalid)?,
        }),
        Some("403" | "404")
            if serde_json::from_slice::<Value>(body)
                .ok()
                .and_then(|v| v["message"].as_str().map(str::to_ascii_lowercase))
                .is_some_and(|s| s.contains("disabled") || s.contains("not enabled")) =>
        {
            Err(Failure::Disabled)
        }
        Some("401") => Err(Failure::Authentication),
        Some("403")
            if !headers
                .to_ascii_lowercase()
                .contains("x-ratelimit-remaining: 0") =>
        {
            Err(Failure::Permission)
        }
        Some("404") => Err(Failure::Unavailable),
        _ => Err(Failure::Transport),
    }
}
impl Access for GitHub {
    fn check(&self, repo: &Slug) -> Result<()> {
        let response = self.get(repo, "")?;
        if !response.body["full_name"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(repo.name()))
        {
            return Err(Failure::Invalid);
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn errors_do_not_echo_response_or_credentials() {
        for (code, error) in [
            (401, Failure::Authentication),
            (403, Failure::Permission),
            (404, Failure::Unavailable),
            (302, Failure::Transport),
            (500, Failure::Transport),
        ] {
            let raw = format!("HTTP/2 {code}\r\n\r\nprivate");
            assert_eq!(parse_response(raw.as_bytes()).err(), Some(error))
        }
        assert!(GitHub::new("github_pat_only_a_fake_value".into()).is_ok());
        assert!(GitHub::new("github_pat_only_a_fake_value\n".into()).is_err());
    }
}
