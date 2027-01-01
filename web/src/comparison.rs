use serde_json::{Value, json};
use stacklens_app::comparison::{Change, Comparison, Selection, Uncertain};

#[laravel::query]
pub(super) struct Pair {
    before: Option<String>,
    after: Option<String>,
}

impl Pair {
    pub fn ids(self) -> laravel::Result<Option<(i64, i64)>> {
        match (self.before, self.after) {
            (None, None) => Ok(None),
            (Some(a), Some(b)) => Ok(Some((
                a.parse().map_err(|_| laravel::abort(400))?,
                b.parse().map_err(|_| laravel::abort(400))?,
            ))),
            _ => Err(laravel::abort(400)),
        }
    }
}

pub(super) fn props(view: Comparison) -> Value {
    let scans: Vec<_> = view
        .scans
        .iter()
        .map(|scan| {
            json!({
                "id":scan.id.to_string(), "at":scan.unix_seconds
            })
        })
        .collect();
    match view.result {
        Selection::FirstScan => json!({"state":"first","scans":scans}),
        Selection::Invalid => json!({"state":"invalid","scans":scans}),
        Selection::Compared {
            before,
            after,
            diff,
            gaps,
        } => {
            let changes:Vec<_> = diff.changes.into_iter().map(|change| {
                let (kind,previous,asset) = match change {
                    Change::Added(asset) => ("Added",None,asset),
                    Change::Removed(asset) => ("Removed",None,asset),
                    Change::Updated{before,after} => ("Updated", Some(json!({"path":before.path,"version":before.version})),after),
                };
                json!({"name":asset.name,"kind":kind,"previous":previous,"origin":super::origin(asset.installation),
                    "path":asset.path,"version":asset.version})
            }).collect();
            let mut warnings: Vec<_> = diff
                .uncertain
                .into_iter()
                .map(|reason| {
                    let (message, paths) = match reason {
                        Uncertain::Ambiguous(paths) => {
                            ("Could not match installations reliably", paths)
                        }
                        Uncertain::UnknownVersion(path) => ("Version unknown", vec![path]),
                        Uncertain::NotChecked(path) => {
                            ("Could not confirm presence or absence", vec![path])
                        }
                    };
                    json!({"message":message,"paths":paths})
                })
                .collect();
            warnings.extend(gaps.into_iter().map(|item| {
                let (reason,paths) = match item.gap {
                    Some(g) => (super::failure(g.reason),vec![g.path]),
                    None => ("Source not scanned",vec![]),
                };
                json!({"message":format!("Scan #{} · {} · {}",item.scan,item.source,reason),"paths":paths})
            }));
            json!({"state":"compared","scans":scans,"before":before.to_string(),"after":after.to_string(),"changes":changes,"warnings":warnings})
        }
    }
}
