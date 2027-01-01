#![forbid(unsafe_code)]

use laravel::foundation::ApplicationBuilder;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use stacklens_app::{Inventory, ReadError, inspect_os};
use stacklens_infra::SystemRelease;

struct Dashboard;

impl inertia::Middleware for Dashboard {}

pub fn configure() -> ApplicationBuilder {
    laravel::Application::configure()
        .with_routing(|routing, _| {
            routing
                .web(|router| {
                    router.get("/", index);
                })
                .health("/up");
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(Dashboard));
            });
        })
}

fn is_local(host: Option<&str>, origin: Option<&str>) -> bool {
    host == Some("127.0.0.1:8000") && matches!(origin, None | Some("http://127.0.0.1:8000"))
}

async fn index(request: Request) -> laravel::Result<Page> {
    laravel::abort_unless(
        is_local(request.header("host"), request.header("origin")),
        403,
    )?;
    let observation = tokio::task::spawn_blocking(|| inspect_os(&SystemRelease))
        .await
        .map_err(|_| laravel::abort(500))?;
    let (status, version, build) = match &observation {
        Inventory::Observed(os) => ("observed", Some(os.version()), Some(os.build())),
        Inventory::Unsupported => ("unsupported", None, None),
        Inventory::Failed(ReadError::InvalidOutput) => ("invalid", None, None),
        Inventory::Failed(_) => ("failed", None, None),
    };
    Ok(inertia::render(
        "Dashboard",
        props! {
            status => status,
            version => version,
            build => build,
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
