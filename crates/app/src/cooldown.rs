use crate::{history::HistoryError, priority::Task};
pub use stacklens_domain::cooldown::{Cooldown, Timing};

pub trait Settings {
    fn cooldown(&self) -> Result<Cooldown, HistoryError>;
    fn save_cooldown(&mut self, value: Cooldown) -> Result<(), HistoryError>;
}

pub struct Schedule {
    pub ready: Vec<(Task, Timing)>,
    pub deferred: Vec<(Task, Timing)>,
}

pub fn schedule(tasks: Vec<Task>, policy: Cooldown, now: i64) -> Schedule {
    let (ready, deferred) = tasks
        .into_iter()
        .map(|task| {
            let timing = policy.timing(task.kind, now);
            (task, timing)
        })
        .partition(|(_, timing)| matches!(timing, Timing::Ready | Timing::WarnNow));
    Schedule { ready, deferred }
}

#[test]
fn schedule_keeps_all_evidence_and_never_delays_end_of_life() {
    use crate::priority::Kind;
    let task = |kind| Task {
        kind,
        name: "tool".into(),
        package: None,
        source: "macos",
        advisory: None,
        path: String::new(),
    };
    let scheduled = schedule(
        vec![
            task(Kind::EndOfLife),
            task(Kind::Update {
                released: None,
                security: true,
            }),
            task(Kind::Update {
                released: Some(1),
                security: false,
            }),
        ],
        Cooldown::default(),
        2,
    );
    assert_eq!(scheduled.ready.len(), 2);
    assert_eq!(scheduled.ready[0].1, Timing::Ready);
    assert_eq!(scheduled.ready[1].1, Timing::WarnNow);
    assert_eq!(scheduled.deferred.len(), 1);
    assert_eq!(scheduled.deferred[0].1, Timing::HoldUntil(604801));
}
