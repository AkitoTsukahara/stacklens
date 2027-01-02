//! Explicit, one-name lookups. The network port cannot receive a repository,
//! installed version, token, or an arbitrary URL.
use super::{
    Failure, Result,
    data::{Data, HistoryStore, Source},
    selected,
};
use crate::collection::Manager;
use stacklens_domain::packages::{PackageVersion, stable};
use std::cmp::Ordering;

pub trait Permission {
    fn registry_allowed(&self) -> Result<bool>;
    fn allow_registry(&mut self, allowed: bool) -> Result<()>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Registry {
    Npm,
    Packagist,
}
#[derive(Debug)]
pub struct Package<'a> {
    registry: Registry,
    name: &'a str,
}
impl<'a> Package<'a> {
    pub fn parse(ecosystem: &str, name: &'a str) -> Option<Self> {
        fn segment(s: &str) -> bool {
            s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
        }
        if name.len() > 214 {
            return None;
        }
        let pair = |s: &str| {
            s.split_once('/')
                .is_some_and(|(a, b)| segment(a) && segment(b))
        };
        let registry = match ecosystem {
            "npm" if segment(name) || name.strip_prefix('@').is_some_and(pair) => Registry::Npm,
            "composer" | "packagist" if pair(name) => Registry::Packagist,
            _ => return None,
        };
        Some(Self { registry, name })
    }
    pub fn registry(&self) -> Registry {
        self.registry
    }
    pub fn name(&self) -> &str {
        self.name
    }
    fn manager(&self) -> Manager {
        match self.registry {
            Registry::Npm => Manager::Npm,
            Registry::Packagist => Manager::Composer,
        }
    }
}

pub trait Releases {
    fn versions(&self, package: &Package<'_>) -> Result<Vec<String>>;
}

pub struct Comparison {
    pub latest: String,
    pub comparisons: Vec<Option<Ordering>>,
}

fn compare(
    package: &Package<'_>,
    releases: &impl Releases,
    versions: &[String],
) -> Result<Comparison> {
    let manager = package.manager();
    let latest = releases
        .versions(package)?
        .iter()
        .filter_map(|v| stable(manager, v))
        .max()
        .ok_or(Failure::Unavailable)?;
    let comparisons = versions
        .iter()
        .map(|v| PackageVersion::parse(manager, v).map(|v| v.cmp(&PackageVersion::from(latest))))
        .collect();
    Ok(Comparison {
        latest: latest.to_string(),
        comparisons,
    })
}

pub fn lookup(
    store: impl HistoryStore + Permission,
    releases: &impl Releases,
    id: i64,
    package: Package<'_>,
    versions: &[String],
) -> Result<Comparison> {
    if !store.registry_allowed()? {
        return Err(Failure::Permission);
    }
    selected(&store, id)?;
    let history = store.history(id, Source::Sbom)?;
    if history.failure.is_some() {
        return Err(Failure::Unavailable);
    }
    let Some((_, Data::Sbom(packages))) = history.last else {
        return Err(Failure::Unavailable);
    };
    if !packages.iter().any(|p| {
        p.name == package.name
            && Package::parse(&p.ecosystem, &p.name)
                .is_some_and(|own| own.registry == package.registry)
    }) {
        return Err(Failure::Invalid);
    }
    // Do not hold a database read transaction while waiting for a registry.
    drop(store);
    drop(packages);
    compare(&package, releases, versions)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fake;
    impl Releases for Fake {
        fn versions(&self, p: &Package<'_>) -> Result<Vec<String>> {
            assert_eq!(p.name(), "demo/lib");
            Ok(["1.9.1", "v1.10.0", "2.0.0-beta.1", "dev-main"]
                .map(String::from)
                .to_vec())
        }
    }
    #[test]
    fn compare_stable_versions_without_guessing_unknown_ranges() {
        let p = Package::parse("composer", "demo/lib").unwrap();
        let result = compare(
            &p,
            &Fake,
            &["1.2.0", "v1.10.0", "1.11.0", ">=1.0"].map(String::from),
        )
        .unwrap();
        assert_eq!(result.latest, "1.10.0");
        assert_eq!(
            result.comparisons,
            [
                Some(Ordering::Less),
                Some(Ordering::Equal),
                Some(Ordering::Greater),
                None
            ]
        );
    }
    #[test]
    fn restrict_names_to_registry_paths() {
        assert!(Package::parse("npm", "@demo/my_lib").is_some());
        for name in [
            "../demo",
            "demo/x/y",
            "demo@latest",
            "demo?proxy",
            "a#b",
            "a%2Fb",
            "a b",
            "demo\nx",
            "@demo/..",
            "@/demo",
            "https://example.org",
        ] {
            assert!(Package::parse("npm", name).is_none());
            assert!(Package::parse("packagist", name).is_none());
        }
        assert!(Package::parse("cargo", "demo").is_none());
    }
}
