use super::{Failure, GitHub, Result, Slug, Value, exchange, parse_response, split_response};
use std::time::{Duration, Instant};

const PREFIX: &str = "https://dgpproduction.blob.core.windows.net/sbom-reports/";
const BUDGET: Duration = Duration::from_secs(45);
const POLLS: usize = 8;

// The signed URL is itself a credential. Only use it on stdin, never on
// the command line, in errors or with the API Authorization header.
enum Target<'a> {
    Api(&'a str),
    Download(&'a str),
}
impl Target<'_> {
    fn config(&self, client: &GitHub) -> Result<String> {
        match self {
            Self::Api(url) => Ok(format!(
                "url = \"{url}\"\nheader = \"Authorization: Bearer {}\"\nheader = \"X-GitHub-Api-Version: 2026-03-10\"\n",
                client.0
            )),
            Self::Download(url)
                if url.starts_with(PREFIX)
                    && url.len() <= 8192
                    && url.contains('?')
                    && url
                        .bytes()
                        .all(|b| b.is_ascii_graphic() && !matches!(b, b'"' | b'\\' | b'#')) =>
            {
                Ok(format!("url = \"{url}\"\n"))
            }
            _ => Err(Failure::Invalid),
        }
    }
}

pub(super) fn read(client: &GitHub, repo: &Slug) -> Result<Value> {
    let start = Instant::now();
    run(
        repo,
        |target| {
            let remaining = BUDGET.saturating_sub(start.elapsed()).as_secs();
            if remaining == 0 {
                return Err(Failure::Pending);
            }
            exchange(&target.config(client)?, remaining.min(30))
        },
        std::thread::sleep,
    )
}

fn run(
    repo: &Slug,
    mut send: impl FnMut(Target<'_>) -> Result<Vec<u8>>,
    mut wait: impl FnMut(Duration),
) -> Result<Value> {
    let base = format!(
        "https://api.github.com/repos/{}/dependency-graph/sbom",
        repo.name()
    );
    let raw = send(Target::Api(&format!("{base}/generate-report")))?;
    let (headers, body) = split_response(&raw)?;
    if status(headers) != Some("201") {
        return unexpected(&raw);
    }
    let response: Value = serde_json::from_slice(body).map_err(|_| Failure::Invalid)?;
    let returned = response["sbom_url"].as_str().ok_or(Failure::Invalid)?;
    let prefix = format!("{base}/fetch-report/");
    let (path, id) = returned.rsplit_once('/').ok_or(Failure::Invalid)?;
    if !format!("{path}/").eq_ignore_ascii_case(&prefix)
        || id.len() != 36
        || !id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
    {
        return Err(Failure::Invalid);
    }
    let url = format!("{prefix}{id}");
    for attempt in 0..POLLS {
        if attempt > 0 {
            wait(Duration::from_secs(2));
        }
        let raw = send(Target::Api(&url))?;
        let (headers, _) = split_response(&raw)?;
        match status(headers) {
            Some("202") => continue,
            Some("302") => {
                let mut locations = headers
                    .lines()
                    .filter_map(|s| s.split_once(':'))
                    .filter(|(key, _)| key.eq_ignore_ascii_case("location"));
                let location = locations.next().ok_or(Failure::Invalid)?.1.trim();
                if locations.next().is_some() {
                    return Err(Failure::Invalid);
                }
                let bytes = send(Target::Download(location))?;
                let (headers, body) = split_response(&bytes)?;
                return match status(headers) {
                    Some("200") => serde_json::from_slice(body).map_err(|_| Failure::Invalid),
                    Some("403" | "404" | "410") => Err(Failure::Expired),
                    _ => Err(Failure::Transport),
                };
            }
            Some("404" | "410") => return Err(Failure::Expired),
            _ => return unexpected(&raw),
        }
    }
    Err(Failure::Pending)
}
fn status(headers: &str) -> Option<&str> {
    headers.split_ascii_whitespace().nth(1)
}
fn unexpected(bytes: &[u8]) -> Result<Value> {
    Err(parse_response(bytes).err().unwrap_or(Failure::Invalid))
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "12345678-1234-1234-1234-123456789abc";
    fn created(owner: &str) -> Vec<u8> {
        let value = serde_json::json!({"sbom_url":format!("https://api.github.com/repos/{owner}/Shop/dependency-graph/sbom/fetch-report/{ID}")});
        format!("HTTP/2 201\r\n\r\n{value}").into_bytes()
    }
    #[test]
    fn polls_only_the_selected_repository_and_downloads_without_credentials() {
        let client = GitHub::new("github_pat_only_a_fake_value".into()).unwrap();
        let mut replies = [
            created("Demo"),
            b"HTTP/2 202\r\n\r\n".to_vec(),
            format!("HTTP/2 302\r\nLocation: {PREFIX}demo?sig=fixture\r\n\r\n").into_bytes(),
            b"HTTP/1.1 200 OK\r\n\r\n{\"packages\":[]}".to_vec(),
        ]
        .into_iter();
        let mut count = 0;
        let result = run(
            &Slug::parse("demo/shop").unwrap(),
            |target| {
                let cfg = target.config(&client)?;
                assert_eq!(cfg.contains(&client.0), matches!(target, Target::Api(_)));
                Ok(replies.next().unwrap())
            },
            |_| count += 1,
        )
        .unwrap();
        assert_eq!(count, 1);
        assert_eq!(result["packages"], serde_json::json!([]));
        for bad in [
            "https://example.org/sbom-reports/file?sig=x",
            "https://dgpproduction.blob.core.windows.net.example.org/sbom-reports/file?sig=x",
            &format!("{PREFIX}file?sig=x\nheader=x"),
        ] {
            assert_eq!(Target::Download(bad).config(&client), Err(Failure::Invalid));
        }
    }
    #[test]
    fn mismatched_expired_and_pending_reports_fail_closed() {
        let repo = Slug::parse("demo/shop").unwrap();
        assert_eq!(
            run(&repo, |_| Ok(created("other")), |_| panic!()),
            Err(Failure::Invalid)
        );
        for (code, reason) in [(404, Failure::Expired), (202, Failure::Pending)] {
            let mut calls = 0;
            let r = run(
                &repo,
                |_| {
                    calls += 1;
                    Ok(if calls == 1 {
                        created("demo")
                    } else {
                        format!("HTTP/2 {code}\r\n\r\n").into_bytes()
                    })
                },
                |_| {},
            );
            assert_eq!(r, Err(reason));
            assert_eq!(calls, if code == 202 { POLLS + 1 } else { 2 });
        }
    }
}
