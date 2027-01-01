//! Observations describe installations, not unique package names.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Installation {
    Homebrew { prefix: String, formula: String },
    Manual,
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
            }
    }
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
}
