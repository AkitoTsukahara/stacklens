use serde_json::{Value, json};
use stacklens_app::impact::{Evidence, Report};

fn rows(evidence: Vec<Evidence>) -> Vec<Value> {
    evidence
        .into_iter()
        .map(|e| {
            json!({
            "scope":e.scope,"position":e.position,"revision":e.revision,
            "source":e.source,"version":e.version,"status":e.status,"observed":e.observed,
            "synced":e.synced,"inactive":e.inactive,"failed":e.failed,"stale":e.stale
            })
        })
        .collect()
}
pub fn props(report: Report) -> Value {
    let products = report
        .products
        .into_iter()
        .filter(|(_, p)| !p.groups.is_empty())
        .map(|((ecosystem, name), p)| {
            let groups = p
                .groups
                .into_iter()
                .map(|g| json!({"ids":g.ids,"evidence":rows(g.evidence)}))
                .collect::<Vec<_>>();
            json!({"name":name,"ecosystem":ecosystem,"groups":groups,"other":rows(p.other)})
        })
        .collect::<Vec<_>>();
    json!({"githubUnreadable":report.github_unreadable,"products":products})
}
