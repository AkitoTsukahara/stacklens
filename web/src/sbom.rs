//! Stateless CycloneDX download. Only App's export projection reaches the serializer.
use laravel::http::{Request, Response};
use serde_json::{Value, json};
use stacklens_app::export::{Component, Product, components};
use stacklens_app::history::HistoryError;
use stacklens_infra::sqlite::SqliteLog;

#[laravel::query]
struct Export {
    scan: i64,
}

pub(super) async fn download(request: Request) -> laravel::Result<Response> {
    let Export { scan } = request.query().await?;
    laravel::abort_unless(scan > 0, 400)?;
    let path = super::database_path();
    let body = tokio::task::spawn_blocking(move || {
        let Some(log) = SqliteLog::open_read_only(&path?)? else {
            return Ok::<_, HistoryError>(None);
        };
        Ok(components(&log, scan)?.map(|items| document(items).to_string()))
    })
    .await
    .map_err(|_| laravel::abort(500))?
    .map_err(|_| laravel::abort(500))?
    .ok_or_else(|| laravel::abort(404))?;
    Ok(Response::new(body)
        .with_header("content-type", "application/vnd.cyclonedx+json")
        .with_header(
            "content-disposition",
            format!("attachment; filename=\"stacklens-device-scan-{scan}.cdx.json\""),
        )
        .with_header("cache-control", "no-store")
        .with_header("x-content-type-options", "nosniff"))
}

fn document(items: Vec<Component>) -> Value {
    let components: Vec<_> = items
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let (kind, purl) = match item.product {
                Product::MacOs => (
                    "operating-system",
                    Some("pkg:generic/apple/macos".to_owned()),
                ),
                Product::Composer => (
                    "application",
                    Some("pkg:composer/composer/composer".to_owned()),
                ),
                Product::Formula => (
                    "application",
                    Some(format!("pkg:brew/{}", encode(&item.name))),
                ),
                Product::ComposerPackage => (
                    "library",
                    Some(format!("pkg:composer/{}", encode(&item.name))),
                ),
                Product::NpmPackage => ("library", Some(format!("pkg:npm/{}", encode(&item.name)))),
                Product::Unidentified => ("library", None),
            };
            let mut value =
                json!({"type":kind,"bom-ref":format!("component-{}",index+1),"name":item.name});
            if let Some(mut purl) = purl {
                if let Some(version) = &item.version {
                    purl.push('@');
                    purl.push_str(&encode(version));
                }
                value["purl"] = json!(purl);
            }
            if let Some(version) = item.version {
                value["version"] = json!(version);
            }
            value
        })
        .collect();
    json!({"bomFormat":"CycloneDX","specVersion":"1.6","version":1,"components":components})
}

// App permits ASCII identifiers only. Slashes delimit npm scopes and Composer vendors.
fn encode(token: &str) -> String {
    token.replace('@', "%40").replace('+', "%2B")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_copies_distinct_and_encodes_package_identifiers() {
        let tool = || Component {
            product: Product::NpmPackage,
            name: "@scope/cli".into(),
            version: Some("1.0.0+build".into()),
        };
        let doc = document(vec![
            tool(),
            tool(),
            Component {
                product: Product::Formula,
                name: "php@8.3".into(),
                version: None,
            },
        ]);
        let items = &doc["components"];
        assert_eq!(items[0]["purl"], "pkg:npm/%40scope/cli@1.0.0%2Bbuild");
        assert_ne!(items[0]["bom-ref"], items[1]["bom-ref"]);
        assert_eq!(items[2]["purl"], "pkg:brew/php%408.3");
        assert!(items[2].get("version").is_none());
    }
}
