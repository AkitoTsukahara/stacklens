//! Calendar dates are interpreted as UTC days. No system clock access.
use crate::advisory::Version;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Runtime {
    Php,
    Node,
}

impl Runtime {
    pub fn series(self, v: Version) -> String {
        match self {
            Self::Php => format!("{}.{}", v.0, v.1),
            Self::Node => v.0.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Date {
    label: String,
    day: i64,
}

impl Date {
    pub fn parse(s: &str) -> Option<Self> {
        if s.len() != 10
            || !s.is_ascii()
            || &s[4..5] != "-"
            || &s[7..8] != "-"
            || ![&s[..4], &s[5..7], &s[8..]]
                .iter()
                .all(|n| n.bytes().all(|b| b.is_ascii_digit()))
        {
            return None;
        }
        let y: i64 = s[..4].parse().ok()?;
        let m: usize = s[5..7].parse().ok()?;
        let d: i64 = s[8..].parse().ok()?;
        let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
        let months = [
            31,
            if leap { 29 } else { 28 },
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ];
        if y < 1970 || !(1..=12).contains(&m) || !(1..=months[m - 1]).contains(&d) {
            return None;
        }
        let days_through = |y: i64| 365 * y + y / 4 - y / 100 + y / 400;
        let day =
            days_through(y - 1) - days_through(1969) + months[..m - 1].iter().sum::<i64>() + d - 1;
        Some(Self {
            label: s.into(),
            day,
        })
    }
    pub fn midnight_utc(&self) -> i64 {
        self.day * 86400
    }
    pub fn reached(&self, seconds: i64) -> bool {
        seconds.div_euclid(86400) >= self.day
    }
    pub fn label(&self) -> &str {
        &self.label
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Active,
    SecurityOnly,
    Maintenance,
    Ended,
    Unknown,
}

#[derive(Debug)]
pub struct Schedule {
    pub runtime: Runtime,
    pub series: String,
    pub start: Date,
    pub transition: Option<Date>,
    pub end: Option<Date>,
}

impl Schedule {
    pub fn valid(&self) -> bool {
        self.transition
            .as_ref()
            .is_none_or(|v| v.day >= self.start.day)
            && self
                .end
                .as_ref()
                .is_none_or(|end| end.day > self.transition.as_ref().unwrap_or(&self.start).day)
    }

    pub fn phase(&self, seconds: i64) -> Phase {
        let day = seconds.div_euclid(86400);
        if !self.valid() || day < self.start.day {
            return Phase::Unknown;
        }
        let Some(end) = &self.end else {
            return Phase::Unknown;
        };
        // PHP publishes last supported days. Node lists the first day of each new phase.
        let crossed = |date: &Date| match self.runtime {
            Runtime::Php => day > date.day,
            Runtime::Node => day >= date.day,
        };
        if crossed(end) {
            return Phase::Ended;
        }
        match &self.transition {
            None => Phase::Unknown,
            Some(t) if !crossed(t) => Phase::Active,
            _ if self.runtime == Runtime::Php => Phase::SecurityOnly,
            _ => Phase::Maintenance,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Phase::*;
    fn date(s: &str) -> Date {
        Date::parse(s).unwrap()
    }
    #[test]
    fn calendar_and_both_support_boundaries() {
        assert_eq!(date("1970-01-01").day, 0);
        assert_eq!(date("2024-02-29").day * 86400, 1709164800);
        for s in [
            "2026-02-29",
            "2100-02-29",
            "2020-00-01",
            "2020-11-31",
            "2024-01-+1",
        ] {
            assert!(Date::parse(s).is_none());
        }
        for (runtime, series, transition, end, first, last) in [
            (
                Runtime::Php,
                "8.3",
                "2025-12-31",
                "2027-12-31",
                [Active, Active, SecurityOnly],
                [SecurityOnly, SecurityOnly, Ended],
            ),
            (
                Runtime::Node,
                "22",
                "2025-10-21",
                "2027-04-30",
                [Active, Maintenance, Maintenance],
                [Maintenance, Ended, Ended],
            ),
        ] {
            let mut schedule = Schedule {
                runtime,
                series: series.into(),
                start: date("2024-04-24"),
                transition: Some(date(transition)),
                end: Some(date(end)),
            };
            for (boundary, expected) in [(transition, first), (end, last)] {
                assert_eq!(
                    [-1, 0, 1].map(|delta| schedule.phase((date(boundary).day + delta) * 86400)),
                    expected
                );
            }
            assert_eq!(schedule.phase(0), Unknown);
            schedule.transition = None;
            assert_eq!(schedule.phase(date(transition).day * 86400), Unknown);
            schedule.end = None;
            assert_eq!(schedule.phase(date(end).day * 86400), Unknown);
        }
    }
}
