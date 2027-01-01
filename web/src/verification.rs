use serde_json::{Value, json};
use stacklens_app::{
    assessment::Advisory,
    report::Snapshot,
    verification::{self, Verdict},
};
use stacklens_infra::sqlite::SqliteLog;

fn label(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Match => "Upstream match",
        Verdict::Fixed => "Fixed version verified",
        Verdict::Returned => "Detected again",
        Verdict::DataChanged => "Advisory changed · fix unverified",
        Verdict::Unverified => "Not verified",
    }
}

pub fn props(
    log: Option<&SqliteLog>,
    scan: Option<i64>,
    current: &Snapshot<Vec<Advisory>>,
) -> Option<Vec<Value>> {
    let (Some(log), Some(scan)) = (log, scan) else {
        return Some(vec![]);
    };
    let cases = verification::review(log, scan, current).ok()?;
    Some(
        cases
            .into_iter()
            .filter(|c| c.observations.len() > 1)
            .map(|case| {
                let observations: Vec<_> = case
                    .observations
                    .iter()
                    .rev()
                    .map(|o| {
                        json!({
                            "scan": o.scan.to_string(),
                            "generation": o.generation.map(|g|g.to_string()),
                            "version": o.version.map(|v|v.to_string()),
                            "path": o.path,
                            "status": label(o.verdict),
                            "fixed": o.fixed.map(|v|v.to_string())
                        })
                    })
                    .collect();
                json!({"id":case.advisory,"observations":observations})
            })
            .collect(),
    )
}
