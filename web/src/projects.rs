use crate::{database_path, now};
use laravel::prelude::*;
use serde_json::{Value, json};
use stacklens_app::{
    history::HistoryError,
    projects::{self, Projects},
};
use stacklens_infra::{
    projects::{Local, resolve},
    sqlite::SqliteLog,
};
// Selection is transient UI state. Only the existing add action resolves
// and registers a path, after the user confirms it.
pub async fn pick(_request: Request) -> laravel::Result<laravel::http::Response> {
    use stacklens_infra::projects::picker::{Selection, choose_folder};
    let result = tokio::task::spawn_blocking(choose_folder)
        .await
        .map_err(|_| laravel::abort(500))?;
    let body = match result {
        Selection::Folder(path) => json!({"path":path}),
        Selection::Cancelled => json!({"path":null}),
        Selection::Unavailable => json!({"unavailable":true}),
    };
    Ok(laravel::http::Response::new(body.to_string())
        .with_header("content-type", "application/json")
        .with_header("x-content-type-options", "nosniff"))
}

#[laravel::input]
struct Input {
    action: String,
    value: Option<String>,
}
pub async fn update(request: Request) -> laravel::Result<Redirect> {
    let input = request.parse::<Input>()?;
    let path = database_path();
    let result = tokio::task::spawn_blocking(move || {
        let value = input.value.unwrap_or_default();
        match input.action.as_str() {
            "add-scan" | "add-root" => {
                let root = resolve(&value).ok_or(HistoryError)?;
                projects::register_and_scan(
                    &mut SqliteLog::open(&path?)?,
                    &Local,
                    &root,
                    input.action == "add-scan",
                    now()?,
                )
            }
            "add" => {
                let root = resolve(&value).ok_or(HistoryError)?;
                projects::register(&mut SqliteLog::open(&path?)?, &root)
            }
            "remove" => {
                let id = value
                    .parse::<i64>()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or(HistoryError)?;
                SqliteLog::open(&path?)?.deselect(id)
            }
            "subfolders" | "root" => {
                let id = value
                    .parse::<i64>()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or(HistoryError)?;
                projects::rescan(
                    &mut SqliteLog::open(&path?)?,
                    &Local,
                    id,
                    input.action == "subfolders",
                    now()?,
                )
            }
            "scan" if value.is_empty() => {
                projects::scan(&mut SqliteLog::open(&path?)?, &Local, now()?)
            }
            _ => Err(HistoryError),
        }
    })
    .await
    .map_err(|_| laravel::abort(500))?;
    if result.is_err() {
        request.session()?.flash("project_error", true);
    }
    Ok(Redirect::to("/").status(303))
}
pub fn props(log: &SqliteLog) -> projects::Result<Vec<Value>> {
    log.projects()?
        .into_iter()
        .map(|p| {
            let latest = log.latest(p.id)?.map(|(_,s)| {
                let locks = s.locks.into_iter().map(lock_props).collect::<Vec<_>>();
                let tools = s.selections.into_iter().map(tool_props).collect::<Vec<_>>();
                let reason = s.head.as_ref().err().map(|issue| match issue {
                    projects::HeadIssue::NoGitDirectory => "No .git in the selected folder. Parent folders were not searched.",
                    projects::HeadIssue::Unreadable => "Could not safely read .git/HEAD or its local branch in the selected folder.",
                    projects::HeadIssue::Unsupported => "Unsupported HEAD or reference format in the selected folder.",
                    projects::HeadIssue::NotRecorded => "No reason recorded for this scan. Scan the project again for details.",
                });
                json!({"at":s.at,"head":s.head.ok(),"headReason":reason,"locks":locks,"tools":tools})
            });
            let subfolders=p.search!=projects::Search::Root;
            let search_incomplete=matches!(p.search,projects::Search::Subfolders{incomplete:true});
            Ok(json!({"subfolders":subfolders,"searchIncomplete":search_incomplete,"id":p.id.to_string(),"root":p.root,"active":p.active,"latest":latest}))
        })
        .collect()
}

fn tool_props(t: projects::Selection) -> Value {
    use projects::Resolution::*;
    let status = match t.resolution() {
        Unsupported => "Unverified · unreadable, dynamic or unsupported selector",
        Incomplete => "Unverified · incomplete directory scan",
        Missing => "Unverified · no matching installation observed",
        Ambiguous => "Unverified · multiple candidates",
        Partial => "Unverified · partial selector",
        Observed => "Exact installation observed",
    };
    json!({"file":t.file,"tool":t.tool,"manager":t.manager,"installed":t.installed,"requested":t.requested,"candidates":t.candidates(),"status":status})
}

fn lock_props(lock: projects::Lock) -> Value {
    let incomplete = lock.incomplete();
    let packages = lock
        .packages
        .into_iter()
        .map(|p| json!({"name":p.name,"version":p.version,"position":p.position,"dev":p.dev}))
        .collect::<Vec<_>>();
    json!({"name":lock.name,"digest":lock.digest,"state":lock.state,"incomplete":incomplete,"packages":packages})
}
