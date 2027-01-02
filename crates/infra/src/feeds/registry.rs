use serde_json::Value;
use stacklens_app::github::{
    Failure, Result,
    registry::{Package, Registry, Releases},
};

pub struct PublicRegistry;
fn url(package: &Package<'_>) -> String {
    match package.registry() {
        Registry::Npm => format!(
            "https://registry.npmjs.org/{}/latest",
            package.name().replace('/', "%2F")
        ),
        Registry::Packagist => format!("https://repo.packagist.org/p2/{}.json", package.name()),
    }
}
impl Releases for PublicRegistry {
    fn versions(&self, package: &Package<'_>) -> Result<Vec<String>> {
        let bytes = super::transfer(&url(package), "=https", 4 * 1024 * 1024)
            .map_err(|_| Failure::Transport)?;
        parse(package, &bytes)
    }
}
fn parse(package: &Package<'_>, bytes: &[u8]) -> Result<Vec<String>> {
    let data: Value = serde_json::from_slice(bytes).map_err(|_| Failure::Invalid)?;
    match package.registry() {
        Registry::Npm if data["name"] == package.name() => Ok(vec![
            data["version"].as_str().ok_or(Failure::Invalid)?.into(),
        ]),
        Registry::Packagist => Ok(data["packages"][package.name()]
            .as_array()
            .ok_or(Failure::Invalid)?
            .iter()
            .filter_map(|r| r["version"].as_str().map(str::to_owned))
            .collect()),
        _ => Err(Failure::Invalid),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn destinations_and_payloads_are_bound_to_the_selected_package() {
        let p = Package::parse("npm", "@demo/ui").unwrap();
        assert_eq!(url(&p), "https://registry.npmjs.org/@demo%2Fui/latest");
        assert_eq!(
            parse(&p, br#"{"name":"@demo/ui","version":"1.2.3"}"#).unwrap(),
            ["1.2.3"]
        );
        assert!(parse(&p, br#"{"name":"other","version":"1.2.3"}"#).is_err());
        let p = Package::parse("packagist", "demo/ui").unwrap();
        assert_eq!(url(&p), "https://repo.packagist.org/p2/demo/ui.json");
        assert_eq!(
            parse(
                &p,
                br#"{"packages":{"demo/ui":[{"version":"v1.3.0"},{"version":"v1.2.0"}]}}"#
            )
            .unwrap(),
            ["v1.3.0", "v1.2.0"]
        );
        assert!(parse(&p, br#"{"packages":{"demo/wrong":[]}}"#).is_err());
    }
}
