use serde_json::Value;
use sha2::{Digest, Sha256};
use stacklens_app::projects::{Lock, Package};
use stacklens_domain::{advisory::Version, asset::Manager};

pub fn parse(name: String, data: &[u8]) -> Lock {
    let result = serde_json::from_slice::<Value>(data)
        .map_err(|_| "Invalid JSON")
        .and_then(|v| {
            if name.rsplit('/').next() == Some("composer.lock") {
                composer(&v)
            } else {
                npm(&v)
            }
        });
    let (state, packages) = match result {
        Ok(p) => ("Parsed", p),
        Err(reason) => (reason, vec![]),
    };
    Lock {
        name,
        digest: Some(format!("{:x}", Sha256::digest(data))),
        state: state.into(),
        packages,
    }
}
type Parsed = Result<Vec<Package>, &'static str>;
fn composer(data: &Value) -> Parsed {
    let mut packages = vec![];
    for field in ["packages", "packages-dev"] {
        if field == "packages-dev" && data.get(field).is_none() {
            continue;
        }
        for item in data[field].as_array().ok_or("Invalid packages")? {
            let name = item["name"]
                .as_str()
                .filter(|n| Manager::Composer.valid_name(n))
                .ok_or("Invalid Composer package")?;
            let alias = data["aliases"]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x["package"] == name));
            let version = item["version"]
                .as_str()
                .map(|v| v.strip_prefix('v').unwrap_or(v))
                .filter(|v| !alias && item["dist"]["type"] != "path" && Version::parse(v).is_some())
                .map(str::to_owned);
            packages.push(Package {
                name: name.into(),
                version,
                position: field.into(),
                dev: field == "packages-dev",
            });
        }
    }
    Ok(packages)
}
fn npm(data: &Value) -> Parsed {
    if !matches!(data["lockfileVersion"].as_u64(), Some(2 | 3)) {
        return Err("Unsupported lockfileVersion (expected 2 or 3)");
    }
    let mut packages = vec![];
    for (path, item) in data["packages"].as_object().ok_or("Invalid packages")? {
        if path.is_empty() {
            continue;
        }
        if !item.is_object() {
            return Err("Invalid npm package");
        }
        let Some(parts) = path.strip_prefix("node_modules/") else {
            // Workspace entries can contain arbitrary paths. Never persist those.
            packages.push(Package {
                name: "(workspace)".into(),
                position: "Local workspace".into(),
                dev: false,
                version: None,
            });
            continue;
        };
        let names = parts.split("/node_modules/");
        if path.len() > 2048 || !names.clone().all(|n| Manager::Npm.valid_name(n)) {
            return Err("Invalid package location");
        }
        let name = names.last().ok_or("Missing package name")?;
        let local = item["link"] == true
            || item.get("name").is_some_and(|v| v != name)
            || item["resolved"]
                .as_str()
                .is_some_and(|v| !v.starts_with("https://") && !v.starts_with("http://"));
        if item.get("dev").is_some_and(|v| !v.is_boolean()) {
            return Err("Invalid development flag");
        }
        let version = item["version"]
            .as_str()
            .filter(|v| {
                !local
                    && stacklens_domain::packages::PackageVersion::parse(Manager::Npm, v).is_some()
            })
            .map(str::to_owned);
        packages.push(Package {
            name: name.into(),
            version,
            position: path.clone(),
            dev: item["dev"] == true,
        });
    }
    Ok(packages)
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn composer_keeps_scope_and_drops_refs() {
        let v = json!({"packages":[{"name":"org/lib","version":"v2.1.0"}],"packages-dev":[{"name":"org/dev","version":"dev-main"},{"name":"org/aliased","version":"2.1.0"}],"aliases":[{"package":"org/aliased"}]});
        let p = composer(&v).unwrap();
        assert_eq!(p[0].version.as_deref(), Some("2.1.0"));
        assert!(p[1..].iter().all(|p| p.dev && p.version.is_none()));
        assert!(composer(&json!({})).is_err());
        assert!(composer(&json!({"packages":[]})).unwrap().is_empty());
    }
    #[test]
    fn npm_locations_and_links() {
        for format in [2, 3] {
            let v = json!({"lockfileVersion":format,"packages":{"":{},"node_modules/@org/lib":{"version":"1.0.0"},"node_modules/a/node_modules/@org/lib":{"version":"2.0.0","dev":true},"node_modules/x":{"link":true,"version":"1.0.0"},"node_modules/y":{"resolved":"file:secret","version":"1.0.0"}}});
            let p = npm(&v).unwrap();
            assert_eq!(p.len(), 4);
            assert_eq!(p[0].name, p[1].name);
            assert_ne!(p[0].position, p[1].position);
            assert_ne!(p[0].version, p[1].version);
            assert!(p[1].dev);
            assert!(p[2..].iter().all(|p| p.version.is_none()));
        }
        assert!(npm(&json!({"lockfileVersion":1,"packages":{}})).is_err());
        assert!(npm(&json!({"lockfileVersion":3,"packages":{"node_modules/../foo":{}}})).is_err());
        assert_eq!(parse("composer.lock".into(), b"{").state, "Invalid JSON");
    }
}
