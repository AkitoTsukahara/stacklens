#![forbid(unsafe_code)]

use stacklens_domain::MacOsRelease;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    UnsupportedPlatform,
    CommandFailed,
    InvalidOutput,
}

/// Outbound port. Each adapter reads one local OS installation.
pub trait ReleaseSource {
    fn read(&self) -> Result<MacOsRelease, ReadError>;
}

#[derive(Debug, PartialEq, Eq)]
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
