//! Observations describe installations, not unique package names.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Manager {
    Composer,
    Npm,
}

impl Manager {
    pub fn valid_name(self, name: &str) -> bool {
        fn part(s: &str) -> bool {
            s.starts_with(|c: char| c.is_ascii_alphanumeric())
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        }
        if name.len() > 214 {
            return false;
        }
        match self {
            Self::Composer => name
                .split_once('/')
                .is_some_and(|(vendor, pkg)| part(vendor) && part(pkg)),
            Self::Npm => {
                part(name)
                    || name
                        .strip_prefix('@')
                        .and_then(|s| s.split_once('/'))
                        .is_some_and(|(scope, pkg)| part(scope) && part(pkg))
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Installation {
    Homebrew {
        prefix: String,
        formula: String,
    },
    Manual,
    Global {
        manager: Manager,
        environment: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub installation: Installation,
    pub path: String,
    pub aliases: Vec<String>,
    /// First executable candidate observed on PATH, not evidence of use.
    pub preferred: bool,
    /// None means the installation is known but its version could not be confirmed.
    pub version: Option<String>,
    pub evidence: String,
}

impl Asset {
    /// Reject incomplete evidence instead of manufacturing a version or installation path.
    pub fn is_complete(&self) -> bool {
        let present = |s: &str| !s.trim().is_empty() && !s.contains('\0');
        present(&self.name)
            && present(&self.path)
            && present(&self.evidence)
            && self.version.as_deref().is_none_or(present)
            && self.aliases.iter().all(|a| present(a))
            && match &self.installation {
                Installation::Homebrew { prefix, formula } => present(prefix) && present(formula),
                Installation::Manual => true,
                Installation::Global { environment, .. } => {
                    present(environment) && self.aliases.is_empty() && !self.preferred
                }
            }
    }
}

/// Group observations of the same canonical file, preserving distinct installations
/// even when both have the same name and version.
pub fn distinct_installations(assets: impl IntoIterator<Item = Asset>) -> Vec<Asset> {
    let mut copies = std::collections::BTreeMap::<String, Asset>::new();
    for mut candidate in assets {
        if let Some(known) = copies.get_mut(&candidate.path) {
            if matches!(candidate.installation, Installation::Homebrew { .. })
                && matches!(known.installation, Installation::Manual)
            {
                std::mem::swap(known, &mut candidate);
            }
            known.preferred |= candidate.preferred;
            known.aliases.extend(candidate.aliases);
        } else {
            copies.insert(candidate.path.clone(), candidate);
        }
    }
    copies
        .into_values()
        .map(|mut asset| {
            asset.aliases.retain(|alias| alias != &asset.path);
            asset.aliases.sort();
            asset.aliases.dedup();
            asset
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_version_still_requires_identifying_evidence() {
        let asset = Asset {
            name: "composer".into(),
            installation: Installation::Manual,
            path: "/fixture/composer.phar".into(),
            preferred: false,
            aliases: vec![],
            version: None,
            evidence: "Composer PHAR, version unavailable".into(),
        };
        assert!(asset.is_complete());
        for field in ["", " ", "a\0b"] {
            let mut invalid = asset.clone();
            invalid.evidence = field.into();
            assert!(!invalid.is_complete());
            let mut invalid = asset.clone();
            invalid.version = Some(field.into());
            assert!(!invalid.is_complete());
        }
    }

    #[test]
    fn a_link_and_two_copies_are_two_installations_even_at_the_same_version() {
        let manual = Asset {
            name: "composer".into(),
            installation: Installation::Manual,
            path: "/manual/composer.phar".into(),
            aliases: vec![],
            preferred: false,
            version: Some("2.8.1".into()),
            evidence: "PHAR".into(),
        };
        let brew = Asset {
            installation: Installation::Homebrew {
                prefix: "/brew".into(),
                formula: "composer".into(),
            },
            path: "/brew/composer".into(),
            aliases: vec!["/bin/composer".into()],
            evidence: "receipt".into(),
            ..manual.clone()
        };
        let link = Asset {
            path: brew.path.clone(),
            preferred: true,
            aliases: vec!["/bin/composer".into(), "/tools/composer".into()],
            ..manual.clone()
        };
        let copies = distinct_installations([link, manual, brew]);
        assert_eq!(copies.len(), 2);
        assert_eq!(copies[0].aliases, ["/bin/composer", "/tools/composer"]);
        assert_eq!(copies[0].evidence, "receipt");
        assert!(copies[0].preferred);
        assert!(!copies[1].preferred);
    }
}
