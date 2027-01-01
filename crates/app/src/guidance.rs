use stacklens_domain::asset::{Asset, Installation};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Guidance {
    Brew { command: Option<&'static str> },
    Manual,
}

/// Only fixed, reviewed commands. No observed filename or prefix is interpolated.
pub fn guidance(asset: &Asset) -> Option<Guidance> {
    if asset.name != "composer" {
        return None;
    }
    match &asset.installation {
        Installation::Homebrew { formula, prefix } if formula == "composer" => {
            Some(Guidance::Brew {
                command: match prefix.as_str() {
                    "/opt/homebrew" => Some("/opt/homebrew/bin/brew upgrade composer"),
                    "/usr/local" => Some("/usr/local/bin/brew upgrade composer"),
                    _ => None,
                },
            })
        }
        Installation::Manual => Some(Guidance::Manual),
        _ => None,
    }
}

#[test]
fn never_interpolates_observed_paths_or_offers_commands_for_unknown_origins() {
    let mut asset = Asset {
        name: "composer".into(),
        path: "/test/$(echo suspicious); composer".into(),
        installation: Installation::Manual,
        version: None,
        aliases: vec![],
        evidence: String::new(),
        preferred: true,
    };
    assert_eq!(guidance(&asset), Some(Guidance::Manual));
    let brew = |prefix: &str, formula: &str| Installation::Homebrew {
        prefix: prefix.into(),
        formula: formula.into(),
    };
    asset.installation = brew("/opt/homebrew", "composer");
    assert_eq!(
        guidance(&asset),
        Some(Guidance::Brew {
            command: Some("/opt/homebrew/bin/brew upgrade composer")
        })
    );
    asset.installation = brew("/opt/homebrew;echo", "composer");
    assert_eq!(guidance(&asset), Some(Guidance::Brew { command: None }));
    asset.installation = brew("/opt/homebrew", "other/tap/composer");
    assert_eq!(guidance(&asset), None);
}
