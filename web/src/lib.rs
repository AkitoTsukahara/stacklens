#![forbid(unsafe_code)]

pub mod backup;
mod checks;
mod comparison;
mod cooldown;
mod decisions;
mod github;
mod impact;
mod policies;
mod projects;
mod sbom;
mod verification;

use laravel::config::database::Source;
use laravel::foundation::ApplicationBuilder;
use laravel::http::{Next, Response, middleware};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Value, json};
use stacklens_app::collection::{Failure, Installation, Manager, Observations};
use stacklens_app::history::{DeviceHistory, HistoryError, latest_inventory, scan_device};
use stacklens_app::{Inventory, ReadError};
use stacklens_infra::SystemRelease;
use stacklens_infra::global::{ComposerGlobals, NpmGlobals};
use stacklens_infra::homebrew::{Formulae, HomebrewComposer};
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
                    router.get("/privacy.html", policies::privacy);
                    router.get("/security.html", policies::security);
                    router.get("/style.css", policies::style);
                    router.get("/policy.css", policies::policy_style);
                    router.get("/mark.svg", policies::mark);
                    router.post("/github", github::update);
                    router.post("/github/repositories", github::repositories);
                    router.post("/github/sync", github::sync);
                    router.post("/github/versions", github::versions);
                    router.post("/backups", backup::save);
                    router.post("/cooldown", cooldown::save);
                    router.post("/projects", projects::update);
                    router.post("/projects/pick", projects::pick);
                    router.post(
                        "/sync/packagist",
                        checks::sync::<stacklens_infra::feeds::packages::Packagist>,
                    );
                    router.post(
                        "/sync/npm",
                        checks::sync::<stacklens_infra::feeds::packages::Npm>,
                    );
                    router.post("/scans", scan);
                    router.post("/decisions", decisions::save);
                    router.post("/package-decisions", decisions::save_package);
                    router.post("/update-decisions", decisions::save_update);
                    router.post(
                        "/sync/composer",
                        checks::sync::<stacklens_infra::feeds::composer::ComposerFeed>,
                    );
                    router.post(
                        "/sync/php",
                        checks::sync::<stacklens_infra::feeds::runtime::PhpFeed>,
                    );
                    router.post(
                        "/sync/node",
                        checks::sync::<stacklens_infra::feeds::runtime::NodeFeed>,
                    );
                    router.post(
                        "/sync/macos",
                        checks::sync::<stacklens_infra::feeds::macos::MacFeed>,
                    );
                    router.post(
                        "/sync/epss",
                        checks::sync::<stacklens_infra::feeds::evidence::EpssFeed>,
                    );
                    router.post(
                        "/sync/kev",
                        checks::sync::<stacklens_infra::feeds::evidence::KevFeed>,
                    );
                    router.post(
                        "/sync/brew",
                        checks::sync::<stacklens_infra::feeds::distribution::BrewFeed>,
                    );
                    router.post(
                        "/sync/phar",
                        checks::sync::<stacklens_infra::feeds::distribution::PharFeed>,
                    );
                    router.get("/sbom", sbom::download);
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
    Ok(next
        .run(request)
        .await
        .with_header("cache-control", "no-store")
        .with_header("x-frame-options", "DENY")
        .with_header("referrer-policy", "no-referrer"))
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

fn now() -> Result<i64, HistoryError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .map_err(|_| HistoryError)
}

async fn scan(request: Request) -> laravel::Result<Redirect> {
    let saved = tokio::task::spawn_blocking({
        let path = database_path();
        move || {
            let mut log = SqliteLog::open(&path?)?;
            let seconds = now()?;
            let collectors: &[&dyn stacklens_app::collection::Collector] =
                if cfg!(target_os = "macos") {
                    &[
                        &HomebrewComposer,
                        &ComposerPhars,
                        &Formulae,
                        &ComposerGlobals,
                        &NpmGlobals,
                    ]
                } else {
                    &[]
                };
            scan_device(&SystemRelease, collectors, &mut log, seconds)
        }
    })
    .await
    .map_err(|_| laravel::abort(500))?;
    if saved.is_err() {
        request.session()?.flash("save_failed", true);
    }
    Ok(Redirect::to("/").status(303))
}

fn status(history: &Result<Option<DeviceHistory>, HistoryError>) -> &'static str {
    match history {
        Err(_) => "unreadable",
        Ok(None) => "empty",
        Ok(Some(history)) => match history.os.latest.result {
            Inventory::Observed(_) => "observed",
            Inventory::Unsupported => "unsupported",
            Inventory::Failed(ReadError::InvalidOutput) => "invalid",
            Inventory::Failed(_) => "failed",
        },
    }
}

fn origin(installation: Installation) -> String {
    match installation {
        Installation::Global {
            manager,
            environment,
        } => {
            let tool = match manager {
                Manager::Composer => "Composer",
                Manager::Npm => "npm",
            };
            format!("{tool} global · {environment}")
        }
        Installation::Manual => "Manual PHAR".to_string(),
        Installation::Homebrew { prefix, formula } => format!("Homebrew · {formula} · {prefix}"),
    }
}

fn failure(reason: Failure) -> &'static str {
    match reason {
        Failure::Unreadable => "Could not read file or directory",
        Failure::BrokenLink => "Could not resolve link",
        Failure::InvalidMetadata => "Invalid metadata",
        Failure::LimitExceeded => "Scan limit reached",
        Failure::UnsupportedFormat => "Unsupported format or location",
    }
}

fn inventory_props(observations: Observations) -> Value {
    let copies: Vec<_> = observations
        .assets
        .into_iter()
        .map(|asset| {
            let origin = origin(asset.installation);
            json!({
                "name":asset.name,"origin": origin, "path": asset.path, "version": asset.version,
                "aliases": asset.aliases, "preferred": asset.preferred, "evidence": asset.evidence,
            })
        })
        .collect();
    let gaps: Vec<_> = observations
        .gaps
        .into_iter()
        .map(|gap| {
            let reason = failure(gap.reason);
            json!({ "path": gap.path, "reason": reason })
        })
        .collect();
    json!({ "copies": copies, "gaps": gaps })
}

async fn index(request: Request) -> laravel::Result<Page> {
    let path = database_path();
    let backups = backup::props().await;
    let pair = request.query::<comparison::Pair>().await?.ids()?;
    let result = tokio::task::spawn_blocking(move || {
        let Some(log) = SqliteLog::open_read_only(&path?)? else {
            return Ok::<_, HistoryError>((
                None,
                None,
                checks::props(None, None, now()?),
                Some(vec![]),
                Some(vec![]),
            ));
        };
        let current = latest_inventory(&log)?;
        let comparison = current.as_ref().map(|history| {
            stacklens_app::comparison::compare_inventory(&log, history.os.latest.id, pair)
                .map(comparison::props)
                .unwrap_or_else(|_| json!({"state":"unreadable"}))
        });
        let checks = checks::props(Some(&log), current.as_ref(), now()?);
        Ok((
            current,
            comparison,
            checks,
            projects::props(&log).ok(),
            github::props(&log).ok(),
        ))
    })
    .await
    .map_err(|_| laravel::abort(500))?;
    let (history, comparison, checks, projects, repositories) = match result {
        Ok((history, comparison, checks, projects, repositories)) => (
            Ok(history),
            comparison,
            Some(checks),
            projects,
            repositories,
        ),
        Err(e) => (Err(e), None, None, None, None),
    };
    let status = status(&history);
    let (os, composer, groups) = match history.ok().flatten() {
        Some(h) => (Some(h.os), h.composer, h.groups),
        None => (None, None, vec![]),
    };
    let success = os.as_ref().and_then(|h| h.last_success.as_ref());
    let groups: Vec<_> = groups
        .into_iter()
        .map(|c| {
            let title = match c.source.as_str() {
                stacklens_app::collection::FORMULAE => "Homebrew formulae & bundled tools",
                stacklens_app::collection::COMPOSER_GLOBAL => "Composer global packages",
                stacklens_app::collection::NPM_GLOBAL => "npm global packages",
                _ => &c.source,
            };
            json!({"title":title,"inventory":inventory_props(c.observations)})
        })
        .collect();
    Ok(inertia::render(
        "Dashboard",
        props! {
            status => status,
            repositories => repositories,
            backups => backups,
            backupResult => request.session()?.get::<String>("backup_result"),
            cooldownSaved => request.session()?.get::<bool>("cooldown_saved"),
            githubFailed => request.session()?.get::<bool>("github_failed"),
            githubMessage => request.session()?.get::<String>("github_message"),
            projects => projects,
            projectError => request.session()?.get::<bool>("project_error").unwrap_or(false),
            checks => checks,
            decisionFailed => request.session()?.get::<bool>("decision_failed").unwrap_or(false),
            decisionMessage => request.session()?.get::<String>("decision_message"),
            syncFailed => request.session()?.get::<bool>("sync_failed").unwrap_or(false),
            saveFailed => request.session()?.get::<bool>("save_failed").unwrap_or(false),
            attemptedAt => os.as_ref().map(|h| h.latest.unix_seconds),
            observedAt => success.map(|s| s.unix_seconds),
            version => success.map(|s| s.result.version()),
            build => success.map(|s| s.result.build()),
            comparison => comparison,
            groups => groups,
            composer => composer.map(inventory_props),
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
