//! Allow only product identity and public version data to cross the export boundary.
//! Never serialize a collection, source, path, evidence, alias, or environment directly.
use crate::Inventory;
use crate::collection::{ADDITIONAL_SOURCES, composer_inventory};
use crate::history::{HistoryError, ScanLog};
use stacklens_domain::asset::{Asset, Installation, Manager};

#[derive(Debug, PartialEq, Eq)]
pub enum Product {
    MacOs,
    Composer,
    Formula,
    ComposerPackage,
    NpmPackage,
    Unidentified,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Component {
    pub product: Product,
    pub name: String,
    pub version: Option<String>,
}

/// IDs are immutable. A successful empty snapshot is still exportable.
pub fn components(log: &impl ScanLog, id: i64) -> Result<Option<Vec<Component>>, HistoryError> {
    let Some(outcome) = log.outcome(id)? else {
        return Ok(None);
    };
    let mut items = Vec::new();
    if let Inventory::Observed(os) = outcome {
        items.push(Component {
            product: Product::MacOs,
            name: "macOS".into(),
            version: Some(os.version().into()),
        });
    }
    let (other, composer): (Vec<_>, Vec<_>) = log
        .collections(id)?
        .into_iter()
        .partition(|c| ADDITIONAL_SOURCES.contains(&c.source.as_str()));
    if let Some(obs) = composer_inventory(composer) {
        items.extend(obs.assets.into_iter().map(component));
    }
    items.extend(
        other
            .into_iter()
            .flat_map(|c| c.observations.assets)
            .map(component),
    );
    Ok(Some(items))
}

fn public_token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 214
        && !s.split('/').any(|p| {
            let p = p.trim_start_matches('@');
            [
                "ghp_",
                "gho_",
                "ghs_",
                "ghu_",
                "ghr_",
                "github_pat_",
                "npm_",
                "glpat-",
                "sk-",
                "AKIA",
            ]
            .iter()
            .any(|prefix| p.starts_with(prefix))
        })
}

fn formula_name(name: &str) -> bool {
    public_token(name)
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.+-@".contains(&b))
}

fn component(asset: Asset) -> Component {
    let (product, name) = match asset.installation {
        Installation::Manual if asset.name == "composer" => (Product::Composer, "composer".into()),
        Installation::Homebrew { formula, .. }
            if asset.name == "npm" && (formula == "node" || formula.starts_with("node@")) =>
        {
            (Product::NpmPackage, "npm".into())
        }
        Installation::Homebrew { formula, .. } if formula_name(&formula) => {
            (Product::Formula, formula.to_ascii_lowercase())
        }
        Installation::Global { manager, .. }
            if manager.valid_name(&asset.name) && public_token(&asset.name) =>
        {
            match manager {
                Manager::Composer => (Product::ComposerPackage, asset.name.to_ascii_lowercase()),
                Manager::Npm => (Product::NpmPackage, asset.name),
            }
        }
        // A third-party tap can identify its owner. Do not infer homebrew/core.
        Installation::Homebrew { .. } if formula_name(&asset.name) => {
            (Product::Unidentified, asset.name)
        }
        _ => (Product::Unidentified, "Unidentified package".into()),
    };
    let version = asset.version.filter(|v| {
        let v = v.strip_prefix('v').unwrap_or(v);
        v.starts_with(|c: char| c.is_ascii_digit())
            && v.len() <= 128
            && v.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".+-_".contains(&b))
    });
    Component {
        product,
        name,
        version,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn package(name: &str) -> Asset {
        Asset {
            name: name.into(),
            version: Some("2.0.0".into()),
            installation: Installation::Global {
                manager: Manager::Npm,
                environment: "/Users/private".into(),
            },
            path: "/Users/private/tool".into(),
            aliases: vec![],
            preferred: false,
            evidence: "https://private:token@example.com".into(),
        }
    }

    #[test]
    fn no_paths_credentials_or_unvalidated_versions() {
        for name in [
            "/Users/private",
            "https://private:token@example.com",
            "@private/../../tool",
            "npm_private",
            "@org/ghp_private",
        ] {
            let mut asset = package(name);
            asset.version = Some("dev-/Users/private".into());
            let item = component(asset);
            assert_eq!(item.product, Product::Unidentified);
            assert!(item.version.is_none());
            assert!(!format!("{item:?}").contains("private"));
        }
        let item = component(package("@scope/cli"));
        assert_eq!(item.name, "@scope/cli");
        assert_eq!(item.version.as_deref(), Some("2.0.0"));
        assert!(!format!("{item:?}").contains("private"));
    }
}
