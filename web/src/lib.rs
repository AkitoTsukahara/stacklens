#![forbid(unsafe_code)]

use laravel::config::database::Source;
use laravel::foundation::ApplicationBuilder;
use laravel::http::{Next, Response, middleware};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use stacklens_app::history::{HistoryError, OsHistory, scan_device};
use stacklens_app::{Inventory, ReadError};
use stacklens_infra::SystemRelease;
use stacklens_infra::homebrew::HomebrewComposer;
use stacklens_infra::phar::ComposerPhars;
use stacklens_infra::sqlite::SqliteLog;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

struct Dashboard;

impl inertia::Middleware for Dashboard {}

pub fn configure() -> ApplicationBuilder {
    laravel::Application::configure()
        .with_routing(|routing, _| {
            routing
                .web(|router| {
                    router.get("/", index);
                    router.post("/scans", scan);
                })
                .health("/up");
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.prepend(local_requests);
                web.append(inertia::middleware(Dashboard));
            });
        })
}

fn is_local(host: Option<&str>, origin: Option<&str>) -> bool {
    host == Some("127.0.0.1:8000") && matches!(origin, None | Some("http://127.0.0.1:8000"))
}

#[middleware]
async fn local_requests(request: Request, next: Next) -> laravel::Result<Response> {
    let mut request = request;
    laravel::abort_unless(
        is_local(request.header("host"), request.header("origin"))
            && request.headers().get_all("origin").iter().count() <= 1
            && (!request.headers().contains_key("origin") || request.header("origin").is_some()),
        403,
    )?;
    // Require Laravel's session token even when the browser also reports same-origin.
    request.headers_mut().remove("sec-fetch-site");
    Ok(next.run(request).await)
}

fn database_path() -> Result<PathBuf, HistoryError> {
    let config = laravel::config();
    let db = &config.database;
    let connection = db.connections.get(&db.default).ok_or(HistoryError)?;
    let Source::Url(url) = &connection.source else {
        return Err(HistoryError);
    };
    let path = url.strip_prefix("sqlite://").ok_or(HistoryError)?;
    let path = path.strip_suffix("?mode=rwc").unwrap_or(path);
    if path.is_empty() || path.contains('?') || path == ":memory:" {
        return Err(HistoryError);
    }
    Ok(config.app.base_path.join(path))
}

async fn scan(request: Request) -> laravel::Result<Redirect> {
    let saved = tokio::task::spawn_blocking({
        let path = database_path();
        move || {
            let mut log = SqliteLog::open(&path?)?;
            let seconds = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| HistoryError)?
                .as_secs();
            let collectors: &[&dyn stacklens_app::collection::Collector] =
                if cfg!(target_os = "macos") {
                    &[&HomebrewComposer, &ComposerPhars]
                } else {
                    &[]
                };
            scan_device(&SystemRelease, collectors, &mut log, seconds as i64)
        }
    })
    .await
    .map_err(|_| laravel::abort(500))?;
    if saved.is_err() {
        request.session()?.flash("save_failed", true);
    }
    Ok(Redirect::to("/").status(303))
}

fn status(history: &Result<Option<OsHistory>, HistoryError>) -> &'static str {
    match history {
        Err(_) => "unreadable",
        Ok(None) => "empty",
        Ok(Some(history)) => match history.latest.result {
            Inventory::Observed(_) => "observed",
            Inventory::Unsupported => "unsupported",
            Inventory::Failed(ReadError::InvalidOutput) => "invalid",
            Inventory::Failed(_) => "failed",
        },
    }
}

async fn index(request: Request) -> laravel::Result<Page> {
    let path = database_path();
    let history = tokio::task::spawn_blocking(move || SqliteLog::read(&path?))
        .await
        .map_err(|_| laravel::abort(500))?;
    let current = history.as_ref().ok().and_then(Option::as_ref);
    let success = current.and_then(|h| h.last_success.as_ref());
    Ok(inertia::render(
        "Dashboard",
        props! {
            status => status(&history),
            saveFailed => request.session()?.get::<bool>("save_failed").unwrap_or(false),
            attemptedAt => current.map(|h| h.latest.unix_seconds),
            observedAt => success.map(|s| s.unix_seconds),
            version => success.map(|s| s.result.version()),
            build => success.map(|s| s.result.build()),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::is_local;
    #[test]
    fn rejects_unknown_hosts_and_cross_origin_requests() {
        let host = Some("127.0.0.1:8000");
        assert!(is_local(host, None));
        assert!(is_local(host, Some("http://127.0.0.1:8000")));
        assert!(!is_local(None, None));
        assert!(!is_local(Some("example.org:8000"), None));
        assert!(!is_local(host, Some("https://example.org")));
    }
}
