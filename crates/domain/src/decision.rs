use crate::support::Date;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Status {
    Open,
    Investigating,
    Planned,
    Accepted,
    FalsePositive,
    Done,
}
impl Status {
    pub fn code(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Investigating => "investigating",
            Self::Planned => "planned",
            Self::Accepted => "accepted",
            Self::FalsePositive => "false_positive",
            Self::Done => "done",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        [
            Self::Open,
            Self::Investigating,
            Self::Planned,
            Self::Accepted,
            Self::FalsePositive,
            Self::Done,
        ]
        .into_iter()
        .find(|v| v.code() == s)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Decision {
    pub status: Status,
    pub reason: String,
    pub review: Option<Date>,
}

impl Decision {
    pub fn new(status: Status, reason: &str, review: Option<&str>, at: i64) -> Option<Self> {
        let reason = reason.trim();
        if reason.chars().count() > 1000 || reason.contains('\0') {
            return None;
        }
        let review = match (status, review) {
            (Status::Accepted, Some(s)) if !reason.is_empty() => {
                let date = Date::parse(s)?;
                if date.reached(at) {
                    return None;
                }
                Some(date)
            }
            (Status::Accepted, _) | (_, Some(_)) => return None,
            (_, None) => None,
        };
        Some(Self {
            status,
            reason: reason.into(),
            review,
        })
    }
    /// A review date affects the action queue only. It is not evidence of a fix.
    pub fn on_hold(&self, now: i64) -> bool {
        self.status == Status::Accepted && self.review.is_some() && !self.due(now)
    }

    pub fn due(&self, now: i64) -> bool {
        self.review.as_ref().is_some_and(|date| date.reached(now))
    }
}

#[test]
fn risk_requires_future_review_and_reason_and_is_due_on_the_utc_day() {
    let accept = |s, d| Decision::new(Status::Accepted, s, d, 0);
    for date in [None, Some("1970-01-01"), Some("2026-02-29")] {
        assert!(accept("reason", date).is_none());
    }
    let tomorrow = Some("1970-01-02");
    assert!(accept("  ", tomorrow).is_none());
    let decision = accept("local only", tomorrow).unwrap();
    assert!(!decision.due(86399));
    assert!(decision.due(86400));
    assert!(decision.due(86401));
    assert!(Decision::new(Status::Done, "", tomorrow, 0).is_none());
}
