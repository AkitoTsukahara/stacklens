#![forbid(unsafe_code)]
pub mod assessment;
pub mod backup;
pub mod catalog;
pub mod evidence;
pub mod github;
pub mod impact;
pub mod overview;
pub mod package_decision;
pub mod packages;
pub mod projects;

pub mod collection;
pub mod comparison;
pub mod cooldown;
pub mod decision;
pub mod export;
pub mod guidance;
pub mod history;
pub mod hold;
pub mod priority;
pub mod report;
pub mod runtime;
pub mod updates;
pub mod verification;
use stacklens_domain::MacOsRelease;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    UnsupportedPlatform,
    CommandFailed,
    InvalidOutput,
}

/// Outbound port. Each adapter reads one local OS installation.
pub trait ReleaseSource {
    const NAME: &'static str;
    fn read(&self) -> Result<MacOsRelease, ReadError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inventory {
    Observed(MacOsRelease),
    Unsupported,
    Failed(ReadError),
}

pub fn inspect_os(source: &impl ReleaseSource) -> Inventory {
    match source.read() {
        Ok(os) => Inventory::Observed(os),
        Err(ReadError::UnsupportedPlatform) => Inventory::Unsupported,
        Err(error) => Inventory::Failed(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fake(Result<MacOsRelease, ReadError>);
    impl ReleaseSource for Fake {
        const NAME: &'static str = "fake";
        fn read(&self) -> Result<MacOsRelease, ReadError> {
            self.0.clone()
        }
    }

    #[test]
    fn returns_the_observed_release() {
        let os = MacOsRelease::parse("15.1", "24B83").unwrap();
        assert_eq!(inspect_os(&Fake(Ok(os.clone()))), Inventory::Observed(os));
    }

    #[test]
    fn distinguishes_unsupported_from_failure() {
        assert_eq!(
            inspect_os(&Fake(Err(ReadError::UnsupportedPlatform))),
            Inventory::Unsupported
        );
        for error in [ReadError::CommandFailed, ReadError::InvalidOutput] {
            assert_eq!(inspect_os(&Fake(Err(error))), Inventory::Failed(error));
        }
    }
}
