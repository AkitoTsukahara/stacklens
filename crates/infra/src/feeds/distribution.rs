use serde_json::Value;
use stacklens_app::{
    assessment::Version,
    catalog::{Feed, SyncError},
};

pub struct BrewFeed;
pub struct PharFeed;

impl Feed for BrewFeed {
    type Data = Vec<Version>;
    const ID: &str = "brew";
    const URL: &str = "https://formulae.brew.sh/api/formula/composer.json";
    fn decode(bytes: &[u8]) -> Result<Self::Data, SyncError> {
        let root: Value = serde_json::from_slice(bytes).map_err(|_| SyncError::Invalid)?;
        if root["name"] != "composer" || root["tap"] != "homebrew/core" {
            return Err(SyncError::Invalid);
        }
        let version = root["versions"]["stable"]
            .as_str()
            .and_then(Version::parse)
            .ok_or(SyncError::Invalid)?;
        Ok(vec![version])
    }
}

impl Feed for PharFeed {
    type Data = Vec<Version>;
    const ID: &str = "phar";
    const URL: &str = "https://getcomposer.org/versions";
    fn decode(bytes: &[u8]) -> Result<Self::Data, SyncError> {
        let root: Value = serde_json::from_slice(bytes).map_err(|_| SyncError::Invalid)?;
        let rows = root["stable"]
            .as_array()
            .filter(|v| !v.is_empty())
            .ok_or(SyncError::Invalid)?;
        rows.iter()
            .map(|row| {
                let label = row["version"].as_str().ok_or(SyncError::Invalid)?;
                if row["path"] != format!("/download/{label}/composer.phar") {
                    return Err(SyncError::Invalid);
                }
                Version::parse(label).ok_or(SyncError::Invalid)
            })
            .collect()
    }
}

#[test]
fn rejects_other_products_or_injected_download_links() {
    assert!(
        BrewFeed::decode(br#"{"name":"composer","tap":"unknown","versions":{"stable":"2.2.2"}}"#)
            .is_err()
    );
    assert!(
        PharFeed::decode(br#"{"stable":[{"version":"2.2.2","path":"https://invalid.example"}]}"#)
            .is_err()
    );
}
