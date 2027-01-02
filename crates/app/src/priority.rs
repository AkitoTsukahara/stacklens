use crate::{
    assessment::Impact,
    evidence::Sources,
    report::CopyCheck,
    runtime::{Phase, RuntimeCheck},
    updates::Update,
};
pub use stacklens_domain::priority::{Context, Kind, Reason};

pub struct Task {
    pub package: Option<usize>,
    pub kind: Kind,
    pub name: String,
    pub path: String,
    pub advisory: Option<String>,
    pub source: &'static str,
}

fn sort(tasks: &mut [Task]) {
    tasks.sort_by(|a, b| {
        (a.kind.order(), &a.name, &a.path, &a.advisory).cmp(&(
            b.kind.order(),
            &b.name,
            &b.path,
            &b.advisory,
        ))
    });
}

pub fn tasks(
    copies: &[CopyCheck<'_>],
    sources: Sources<'_>,
    runtimes: &[RuntimeCheck<'_>],
    mut tasks: Vec<Task>,
    os: Option<&Update<'_>>,
) -> Vec<Task> {
    for copy in copies {
        for f in &copy.assessment.findings {
            if f.impact == Impact::Backported {
                continue;
            }
            let exploited = sources
                .for_advisory(f.advisory)
                .iter()
                .any(|e| e.listed_on.is_some());
            tasks.push(Task {
                package: None,
                name: "Composer".into(),
                path: copy.path.into(),
                source: "composer",
                advisory: Some(f.advisory.id.clone()),
                kind: Kind::Vulnerability {
                    exploited,
                    cvss: f.advisory.cvss,
                    usage: Context::Unknown,
                    exposure: Context::Unknown,
                    uncertain_patch: f.impact == Impact::Unverified,
                },
            });
        }
    }
    for r in runtimes.iter().filter(|r| r.phase == Phase::Ended) {
        tasks.push(Task {
            package: None,
            name: format!("{} {}", r.name, r.version.unwrap_or_default()),
            path: r.path.into(),
            source: r.source,
            advisory: None,
            kind: Kind::EndOfLife,
        });
    }
    if let Some(os) = os {
        for release in [os.same_series, os.migration].into_iter().flatten() {
            tasks.push(Task {
                package: None,
                name: format!("macOS {}", release.label),
                path: String::new(),
                source: "macos",
                advisory: None,
                kind: Kind::Update {
                    released: release.released,
                    security: release.security,
                },
            });
        }
    }
    sort(&mut tasks);
    tasks
}

#[test]
fn ties_are_independent_of_scan_order() {
    let mut items = ["/b", "/a"].map(|path| Task {
        path: path.into(),
        package: None,
        name: "PHP".into(),
        kind: Kind::EndOfLife,
        source: "php",
        advisory: None,
    });
    sort(&mut items);
    assert_eq!(items[0].path, "/a");
    items.reverse();
    sort(&mut items);
    assert_eq!(items[0].path, "/a");
}
