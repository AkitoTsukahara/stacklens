//! Fixed assets shared with GitHub Pages. No filesystem lookups or user data.
use laravel::http::Response;

fn asset(content_type: &'static str, body: &'static str) -> Response {
    Response::new(body)
        .with_header("content-type", content_type)
        .with_header("x-content-type-options", "nosniff")
}

pub async fn privacy() -> Response {
    asset(
        "text/html; charset=utf-8",
        include_str!("../../site/privacy.html"),
    )
}

pub async fn security() -> Response {
    asset(
        "text/html; charset=utf-8",
        include_str!("../../site/security.html"),
    )
}

pub async fn style() -> Response {
    asset(
        "text/css; charset=utf-8",
        include_str!("../../site/style.css"),
    )
}

pub async fn policy_style() -> Response {
    asset(
        "text/css; charset=utf-8",
        include_str!("../../site/policy.css"),
    )
}

pub async fn mark() -> Response {
    asset("image/svg+xml", include_str!("../../site/mark.svg"))
}
