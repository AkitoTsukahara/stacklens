//! A failed path does not invalidate observations from other paths.

use stacklens_domain::asset::{Asset, distinct_installations};
pub use stacklens_domain::asset::{Installation, Manager};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Unreadable,
    InvalidMetadata,
    BrokenLink,
    UnsupportedFormat,
    LimitExceeded,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gap {
    pub path: String,
    pub reason: Failure,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Observations {
    pub assets: Vec<Asset>,
    pub gaps: Vec<Gap>,
    pub checked_environments: std::collections::BTreeSet<String>,
    pub absent: std::collections::BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Collection {
    pub source: String,
    pub observations: Observations,
}

pub const FORMULAE: &str = "homebrew/formulae";
pub const COMPOSER_GLOBAL: &str = "global/composer";
pub const NPM_GLOBAL: &str = "global/npm";
pub const ADDITIONAL_SOURCES: &[&str] = &[FORMULAE, COMPOSER_GLOBAL, NPM_GLOBAL];

pub trait Collector {
    fn source(&self) -> &str;
    fn collect(&self) -> Observations;
}

/// Empty observations mean the source was checked. An absent source was not checked.
pub fn collect_assets(sources: &[&dyn Collector]) -> Vec<Collection> {
    sources
        .iter()
        .map(|source| {
            let mut observations = source.collect();
            let mut assets = Vec::new();
            for asset in observations.assets {
                if asset.is_complete() {
                    assets.push(asset);
                } else {
                    if let Installation::Global { environment, .. } = &asset.installation {
                        observations.checked_environments.remove(environment);
                    }
                    observations.gaps.push(Gap {
                        path: asset.path,
                        reason: Failure::InvalidMetadata,
                    });
                }
            }
            observations.assets = assets;
            Collection {
                source: source.source().to_owned(),
                observations,
            }
        })
        .collect()
}

/// None means this snapshot predates Composer collection.
pub fn composer_inventory(collections: Vec<Collection>) -> Option<Observations> {
    let mut inventory = Observations::default();
    let mut checked = false;
    for collection in collections {
        if matches!(
            collection.source.as_str(),
            "homebrew/composer" | "manual/composer"
        ) {
            checked = true;
            inventory.assets.extend(collection.observations.assets);
            inventory.absent.extend(collection.observations.absent);
            inventory.gaps.extend(collection.observations.gaps);
        }
    }
    inventory.assets = distinct_installations(inventory.assets);
    checked.then_some(inventory)
}

#[cfg(test)]
mod tests {
    use super::*;
    use stacklens_domain::asset::Installation;

    struct Fixture(&'static str, Observations);
    impl Collector for Fixture {
        fn source(&self) -> &str {
            self.0
        }
        fn collect(&self) -> Observations {
            self.1.clone()
        }
    }

    #[test]
    fn preserves_unknown_versions_empty_sources_and_partial_failures() {
        let asset = Asset {
            name: "composer".into(),
            installation: Installation::Manual,
            path: "/fixture/composer.phar".into(),
            preferred: false,
            aliases: vec![],
            version: None,
            evidence: "PHAR manifest".into(),
        };
        let malformed = Asset {
            path: "/fixture/invalid".into(),
            evidence: String::new(),
            ..asset.clone()
        };
        let gap = Gap {
            path: "/fixture/denied".into(),
            reason: Failure::Unreadable,
        };
        let partial = Fixture(
            "manual",
            Observations {
                checked_environments: Default::default(),
                absent: Default::default(),
                assets: vec![malformed, asset.clone()],
                gaps: vec![gap.clone()],
            },
        );
        let empty = Fixture("brew", Observations::default());
        let results = collect_assets(&[&partial, &empty]);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].source, "manual");
        assert_eq!(results[0].observations.assets, [asset]);
        assert_eq!(
            results[0].observations.gaps,
            [
                gap,
                Gap {
                    path: "/fixture/invalid".into(),
                    reason: Failure::InvalidMetadata,
                }
            ]
        );
        assert_eq!(results[1].observations, Observations::default());
        assert!(collect_assets(&[]).is_empty());
    }
}
