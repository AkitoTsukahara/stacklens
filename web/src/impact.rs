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
    let mut github = serde_json::Map::new();
    for (id, review) in report.reviews {
        let mut findings = Vec::new();
        for ((ecosystem, name), product) in review.products {
            for group in product.groups {
                let evidence=group.evidence.into_iter().map(|e|json!({
                    "position":e.position, "version":e.version, "alert":e.alert,
                    "fixed":e.fixed,"severity":e.severity.map(|s|format!("{s:?}")),
                    "observed":e.observed, "synced":e.synced,"failed":e.failed,"stale":e.stale
                })).collect::<Vec<_>>();
                findings.push(
                    json!({"ecosystem":ecosystem,"name":name,"ids":group.ids,"evidence":evidence}),
                );
            }
        }
        github.insert(id.to_string(), json!({
            "checked":review.checked,"unverified":review.unverified,"unsupported":review.unsupported,
            "stale":review.stale,"feedFailed":review.feed_failed,"findings":findings
        }));
    }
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
    json!({"githubUnreadable":report.github_unreadable,"github":github,"products":products})
}
