mod data;
mod report;
use serde_json::Value;
use stacklens_app::github::{Access, Candidate, Candidates, Directory, Failure, Result, Slug};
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
    fn report(&self, repo: &Slug) -> Result<Value>;
    fn get(&self, repo: &Slug, suffix: &str) -> Result<Response>;
}
impl ReadApi for GitHub {
    fn report(&self, repo: &Slug) -> Result<Value> {
        report::read(self, repo)
    }
    fn get(&self, repo: &Slug, suffix: &str) -> Result<Response> {
        let url = format!("https://api.github.com/repos/{}{suffix}", repo.name());
        self.request(url)
    }
}

impl Directory for GitHub {
    fn page(&self, number: u32) -> Result<Candidates> {
        let response=self.request(format!("https://api.github.com/user/repos?sort=full_name&direction=asc&per_page=100&page={number}"))?;
        parse_candidates(response, number)
    }
}

fn parse_candidates(response: Response, number: u32) -> Result<Candidates> {
    let more = match response.next {
        Some(Next::Page(n)) if number.checked_add(1) == Some(n) => true,
        None => false,
        _ => return Err(Failure::Invalid),
    };
    let rows = response.body.as_array().ok_or(Failure::Invalid)?;
    if rows.len() > 100 {
        return Err(Failure::Limit);
    }
    let rows = rows
        .iter()
        .map(|r| {
            Ok(Candidate {
                slug: r["full_name"]
                    .as_str()
                    .and_then(Slug::parse)
                    .ok_or(Failure::Invalid)?,
                private: r["private"].as_bool().ok_or(Failure::Invalid)?,
                archived: r["archived"].as_bool().ok_or(Failure::Invalid)?,
                has_issues: r["has_issues"].as_bool().ok_or(Failure::Invalid)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Candidates { rows, more })
}

impl GitHub {
    fn request(&self, url: String) -> Result<Response> {
        let config = format!(
            "url = \"{url}\"\nheader = \"Authorization: Bearer {}\"\n",
            self.0
        );
        parse_response(&exchange(&config, 30)?)
    }
}
fn exchange(config: &str, timeout: u64) -> Result<Vec<u8>> {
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
            &timeout.to_string(),
            "--user-agent",
            "StackLens/0.1",
            "--header",
            "Accept: application/vnd.github+json",
            "--include",
            "--globoff",
            "--config",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Failure::Transport)?;
    let written = child
        .stdin
        .take()
        .expect("piped")
        .write_all(config.as_bytes());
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
    Ok(bytes)
}
fn split_response(bytes: &[u8]) -> Result<(&str, &[u8])> {
    let end = bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or(Failure::Transport)?;
    let headers = std::str::from_utf8(&bytes[..end]).map_err(|_| Failure::Invalid)?;
    let body = &bytes[end + 4..];
    Ok((headers, body))
}
fn parse_response(bytes: &[u8]) -> Result<Response> {
    let (headers, body) = split_response(bytes)?;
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
#[test]
fn directory_reads_validated_metadata_and_follows_only_page_numbers() {
    let reply = br#"HTTP/1.1 200 OK
Link: <https://example.org/user/repos?page=2>; rel="next"

[{"full_name":"Demo/Shop","description":"private","clone_url":"ignore","private":true,"archived":false,"has_issues":true}]"#;
    let wire = String::from_utf8_lossy(reply).replace('\n', "\r\n");
    let result = parse_candidates(parse_response(wire.as_bytes()).unwrap(), 1).unwrap();
    assert_eq!(result.rows[0].slug.name(), "demo/shop");
    assert!(result.rows[0].private && result.rows[0].has_issues && !result.rows[0].archived);
    assert!(result.more);
    assert!(parse_candidates(parse_response(wire.as_bytes()).unwrap(), 2).is_err());
    assert!(
        parse_candidates(
            parse_response(wire.replace("Demo/Shop", "../bad").as_bytes()).unwrap(),
            1
        )
        .is_err()
    );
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
