use crate::priority::Kind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cooldown {
    days: u16,
    pub bypass_security: bool,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Timing {
    Ready,
    WarnNow,
    HoldUntil(i64),
    UnknownDate,
}

impl Default for Cooldown {
    fn default() -> Self {
        Self {
            days: 7,
            bypass_security: true,
        }
    }
}

impl Cooldown {
    pub const MAX_DAYS: u16 = 30;

    // v0.1.7 allowed up to a year. Keep the user's security preference on upgrade.
    pub fn from_saved(days: u16, bypass_security: bool) -> Option<Self> {
        if days > 365 {
            return None;
        }
        Self::new(days.min(Self::MAX_DAYS), bypass_security)
    }

    pub fn new(days: u16, bypass_security: bool) -> Option<Self> {
        (days <= Self::MAX_DAYS).then_some(Self {
            days,
            bypass_security,
        })
    }
    pub fn days(self) -> u16 {
        self.days
    }

    // This controls update prompts only. Findings and end-of-life notices stay visible.
    pub fn timing(self, kind: Kind, now: i64) -> Timing {
        let (released, security) = match kind {
            Kind::EndOfLife => return Timing::Ready,
            Kind::Vulnerability { .. } => (None, true),
            Kind::Update { released, security } => (released, security),
        };
        if security && self.bypass_security {
            return Timing::WarnNow;
        }
        if self.days == 0 {
            return Timing::Ready;
        }
        let Some(start) = released.filter(|s| (0..=now).contains(s)) else {
            return Timing::UnknownDate;
        };
        match start.checked_add(i64::from(self.days) * 86400) {
            Some(end) if now < end => Timing::HoldUntil(end),
            Some(_) => Timing::Ready,
            None => Timing::UnknownDate,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waits_seven_full_days_and_supports_immediate_security_prompts() {
        let policy = Cooldown::default();
        let update = |released, security| Kind::Update { released, security };
        let end = 100 + 7 * 86400;
        let regular = update(Some(100), false);
        assert_eq!(policy.timing(regular, end - 1), Timing::HoldUntil(end));
        assert_eq!(policy.timing(regular, end), Timing::Ready);
        assert_eq!(policy.timing(regular, 99), Timing::UnknownDate);
        assert_eq!(policy.timing(update(None, false), 100), Timing::UnknownDate);
        assert_eq!(policy.timing(update(None, true), 100), Timing::WarnNow);
        assert_eq!(policy.timing(update(Some(100), true), 100), Timing::WarnNow);
        let strict = Cooldown::new(1, false).unwrap();
        assert_eq!(
            strict.timing(update(Some(100), true), 100),
            Timing::HoldUntil(86500)
        );
        assert_eq!(strict.timing(update(None, true), 100), Timing::UnknownDate);
        assert_eq!(strict.timing(Kind::EndOfLife, 100), Timing::Ready);
        assert_eq!(
            Cooldown::new(0, false).unwrap().timing(regular, 100),
            Timing::Ready
        );
        assert!(Cooldown::new(30, true).is_some());
        assert!(Cooldown::new(31, true).is_none());
        assert_eq!(Cooldown::from_saved(365, false), Cooldown::new(30, false));
        assert!(Cooldown::from_saved(366, true).is_none());
    }
}
