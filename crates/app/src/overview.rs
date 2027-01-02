//! Active local matches. One row per ecosystem, package and advisory.
//! Keep individual observations for fixes, review and local decisions.
use crate::packages::{Risk, Severity, Target};
use crate::priority::{Context, Kind, Task};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Overview {
    groups: BTreeMap<(&'static str, String, String), Group>,
    pub tasks: Vec<Task>,
}

pub struct Group {
    pub source: &'static str,
    pub name: String,
    pub id: String,
    pub severity: Severity,
    pub exploited: bool,
    pub rows: Vec<usize>,
    pub scopes: BTreeSet<String>,
}

impl Overview {
    pub fn include(&mut self, row: usize, target: &Target, source: &'static str, risk: &Risk<'_>) {
        if target.inactive {
            return;
        }
        let notice = risk.notice;
        let exploited = risk.evidence.iter().any(|e| e.listed_on.is_some());
        let group = self
            .groups
            .entry((source, target.name.clone(), notice.id.clone()))
            .or_insert_with(|| Group {
                source,
                name: target.name.clone(),
                id: notice.id.clone(),
                severity: notice.severity,
                exploited,
                rows: vec![],
                scopes: BTreeSet::new(),
            });
        group.scopes.insert(target.scope.clone());
        group.rows.push(row);
        self.tasks.push(Task {
            source,
            name: format!(
                "{} {}",
                target.name,
                target.version.as_deref().unwrap_or_default()
            ),
            path: format!("{} · {}", target.scope, target.position),
            advisory: Some(notice.id.clone()),
            package: Some(row),
            kind: Kind::Vulnerability {
                exploited,
                cvss: notice.cvss,
                usage: Context::Unknown,
                exposure: Context::Unknown,
                uncertain_patch: false,
            },
        });
    }

    pub fn groups(self) -> Vec<Group> {
        let mut groups: Vec<_> = self.groups.into_values().collect();
        groups.sort_by_key(|g| Reverse((g.exploited, g.severity)));
        groups
    }
}

#[test]
fn same_advisory_has_separate_positions_and_unique_active_scopes() {
    use crate::{collection::Manager, evidence::Evidence, packages::Notice};
    let mut target = Target {
        scan: Some(1),
        project: Some(1),
        manager: Manager::Npm,
        name: "demo".into(),
        version: Some("1.0.0".into()),
        scope: "a".into(),
        position: "lock".into(),
        observed: 1,
        revision: None,
        inactive: false,
    };
    let notice = Notice {
        id: "GHSA-demo".into(),
        cvss: Some(41),
        severity: Severity::Medium,
        incomplete: false,
        ranges: vec![],
        aliases: vec![],
    };
    let risk = Risk {
        notice: &notice,
        fixed: None,
        evidence: vec![Evidence {
            cve: "CVE-2000-0001",
            probability: None,
            listed_on: Some("2026-01-01"),
        }],
    };
    let mut overview = Overview::default();
    overview.include(0, &target, "npm", &risk);
    target.position = "nested".into();
    overview.include(1, &target, "npm", &risk);
    target.scope = "b".into();
    overview.include(2, &target, "npm", &risk);
    target.inactive = true;
    overview.include(3, &target, "npm", &risk);
    assert_eq!(overview.tasks.len(), 3);
    assert_eq!(
        overview.tasks[0].kind.reason(),
        crate::priority::Reason::Exploited
    );
    let groups = overview.groups();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].scopes.len(), 2);
    assert_eq!(groups[0].rows, vec![0, 1, 2]);
}
