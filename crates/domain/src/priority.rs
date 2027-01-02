//! Explicit order, not a composite score. A PATH hit is not evidence of use.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Context {
    Confirmed,
    Unknown,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Kind {
    Vulnerability {
        exploited: bool,
        cvss: Option<u8>,
        usage: Context,
        exposure: Context,
        uncertain_patch: bool,
    },
    EndOfLife,
    Update {
        released: Option<i64>,
        security: bool,
    },
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
pub enum Reason {
    ExploitedInUse,
    Exploited,
    EndOfLife,
    Security,
    Routine,
}

impl Kind {
    pub fn reason(self) -> Reason {
        match self {
            Self::Vulnerability {
                exploited: true,
                usage: Context::Confirmed,
                ..
            } => Reason::ExploitedInUse,
            Self::Vulnerability {
                exploited: true, ..
            } => Reason::Exploited,
            Self::EndOfLife => Reason::EndOfLife,
            Self::Vulnerability { .. } => Reason::Security,
            Self::Update { security: true, .. } => Reason::Security,
            Self::Update { .. } => Reason::Routine,
        }
    }

    pub fn order(self) -> (Reason, bool, bool, std::cmp::Reverse<Option<u8>>) {
        match self {
            Self::Vulnerability {
                usage,
                exposure,
                cvss,
                ..
            } => (
                self.reason(),
                usage != Context::Confirmed,
                exposure != Context::Confirmed,
                std::cmp::Reverse(cvss),
            ),
            _ => (self.reason(), false, false, std::cmp::Reverse(None)),
        }
    }
}

#[test]
fn confirmed_exploitation_and_usage_come_first() {
    use Context::*;
    let security = |exploited, usage, exposure, cvss| Kind::Vulnerability {
        exploited,
        usage,
        exposure,
        cvss,
        uncertain_patch: false,
    };
    let ordered = [
        security(true, Confirmed, Unknown, None),
        security(true, Unknown, Unknown, Some(95)),
        Kind::EndOfLife,
        security(false, Confirmed, Confirmed, None),
        security(false, Confirmed, Unknown, None),
        security(false, Unknown, Unknown, Some(95)),
        security(false, Unknown, Unknown, Some(70)),
        security(false, Unknown, Unknown, None),
        Kind::Update {
            released: None,
            security: false,
        },
    ];
    assert!(
        ordered
            .windows(2)
            .all(|pair| pair[0].order() < pair[1].order())
    );
}
