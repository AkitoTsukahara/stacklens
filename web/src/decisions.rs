use crate::{database_path, now};
use laravel::prelude::*;
use serde_json::{Value, json};
use stacklens_app::decision::{self, Decision, Entry, Error, Status, Target};
use stacklens_app::package_decision;
use stacklens_app::{
    evidence::Sources, history::latest_inventory, hold, priority, report::snapshot, runtime,
    updates,
};
use stacklens_infra::{
    feeds::{
        composer::ComposerFeed,
        macos::MacFeed,
        packages::{Npm, Packagist},
        runtime::{NodeFeed, PhpFeed},
    },
    sqlite::SqliteLog,
};

#[laravel::input]
struct PackageSubmission {
    scan: String,
    generation: String,
    source: String,
    name: String,
    version: String,
    position: String,
    scope: String,
    advisory: String,
    status: String,
    reason: Option<String>,
    review: Option<String>,
}

impl PackageSubmission {
    fn entry(self, at: i64) -> Result<package_decision::Entry, Error> {
        let status = Status::parse(&self.status).ok_or(Error::Invalid)?;
        let decision = Decision::new(
            status,
            self.reason.as_deref().unwrap_or_default(),
            self.review.as_deref(),
            at,
        )
        .ok_or(Error::Invalid)?;
        Ok(package_decision::Entry {
            scan: self.scan.parse().map_err(|_| Error::Invalid)?,
            generation: self.generation.parse().map_err(|_| Error::Invalid)?,
            source: self.source,
            name: self.name,
            version: self.version,
            position: self.position,
            scope: self.scope,
            advisory: self.advisory,
            at,
            decision,
        })
    }
}

pub async fn save_package(request: Request) -> laravel::Result<Redirect> {
    let input = request.parse::<PackageSubmission>()?;
    let path = database_path();
    let result = tokio::task::spawn_blocking(move || {
        let entry = input.entry(now().map_err(|_| Error::Storage)?)?;
        let mut log =
            SqliteLog::open(&path.map_err(|_| Error::Storage)?).map_err(|_| Error::Storage)?;
        match entry.source.as_str() {
            "npm" => package_decision::record::<Npm>(&mut log, entry),
            "packagist" => package_decision::record::<Packagist>(&mut log, entry),
            _ => Err(Error::Invalid),
        }
    })
    .await
    .map_err(|_| laravel::abort(500))?;
    feedback(request, result)
}

pub fn package_props(
    history: Option<Vec<package_decision::Entry>>,
    now: i64,
) -> Option<Vec<Value>> {
    let history = history?;
    Some(history.into_iter().map(|e|{
        let d=e.decision;
        json!({"name":e.name,"version":e.version,"source":e.source,"scope":e.scope,"position":e.position,
            "advisory":e.advisory,"scan":e.scan.to_string(),"generation":e.generation.to_string(),"at":e.at,
            "status":d.status.code(),"reason":d.reason,"review":d.review.as_ref().map(|r|r.label()),"due":d.due(now)})
    }).collect())
}

#[laravel::input]
struct Submission {
    scan: String,
    generation: String,
    path: String,
    advisory: String,
    status: String,
    reason: Option<String>,
    review: Option<String>,
}

impl Submission {
    fn entry(self, at: i64) -> Result<Entry, Error> {
        let target = Target {
            scan: self.scan.parse().map_err(|_| Error::Invalid)?,
            generation: self.generation.parse().map_err(|_| Error::Invalid)?,
            path: self.path,
            advisory: self.advisory,
        };
        let status = Status::parse(&self.status).ok_or(Error::Invalid)?;
        let decision = Decision::new(
            status,
            self.reason.as_deref().unwrap_or_default(),
            self.review.as_deref(),
            at,
        )
        .ok_or(Error::Invalid)?;
        Ok(Entry {
            target,
            at,
            decision,
        })
    }
}

pub async fn save(request: Request) -> laravel::Result<Redirect> {
    let input = request.parse::<Submission>()?;
    let path = database_path();
    let result = tokio::task::spawn_blocking(move || {
        let entry = input.entry(now().map_err(|_| Error::Storage)?)?;
        let mut log =
            SqliteLog::open(&path.map_err(|_| Error::Storage)?).map_err(|_| Error::Storage)?;
        decision::record::<ComposerFeed>(&mut log, entry)
    })
    .await
    .map_err(|_| laravel::abort(500))?;
    feedback(request, result)
}

fn feedback(request: Request, result: Result<(), Error>) -> laravel::Result<Redirect> {
    request.session()?.flash("decision_failed", result.is_err());
    let message = match result {
        Ok(()) => "Decision saved. Scan results are unchanged.",
        Err(Error::Invalid) => {
            "Invalid decision. Accepting risk requires a reason and a future review date (UTC)."
        }
        Err(Error::Stale) => {
            "This finding changed. Review the latest scan before recording a decision."
        }
        Err(Error::Storage) => "Could not save the decision. Check the local database.",
    };
    request
        .session()?
        .flash("decision_message", message.to_owned());
    Ok(Redirect::to("/").status(303))
}

#[laravel::input]
struct UpdateSubmission {
    scan: String,
    generation: String,
    source: String,
    name: String,
    path: Option<String>,
    status: String,
    reason: Option<String>,
    review: Option<String>,
}

pub async fn save_update(request: Request) -> laravel::Result<Redirect> {
    let input = request.parse::<UpdateSubmission>()?;
    let path = database_path();
    let result = tokio::task::spawn_blocking(move || {
        let at = now().map_err(|_| Error::Storage)?;
        let status = Status::parse(&input.status).ok_or(Error::Invalid)?;
        let decision = Decision::new(
            status,
            input.reason.as_deref().unwrap_or_default(),
            input.review.as_deref(),
            at,
        )
        .ok_or(Error::Invalid)?;
        let submission = hold::Request {
            scan: input.scan.parse().map_err(|_| Error::Invalid)?,
            generation: input.generation.parse().map_err(|_| Error::Invalid)?,
            name: input.name,
            path: input.path.unwrap_or_default(),
            source: input.source,
            decision,
            at,
        };
        let mut log =
            SqliteLog::open(&path.map_err(|_| Error::Storage)?).map_err(|_| Error::Storage)?;
        let history = latest_inventory(&log)
            .map_err(|_| Error::Storage)?
            .ok_or(Error::Stale)?;
        let php = snapshot::<PhpFeed>(Some(&log), at);
        let node = snapshot::<NodeFeed>(Some(&log), at);
        let mac = snapshot::<MacFeed>(Some(&log), at);
        let runtimes = runtime::checks(Some(&history), &php, &node, at);
        let os = updates::check(Some(&history), &mac);
        let tasks = priority::tasks(
            &[],
            Sources {
                epss: None,
                kev: None,
            },
            &runtimes,
            vec![],
            os.as_ref(),
        );
        hold::record(&mut log, submission, &history, &tasks)
    })
    .await
    .map_err(|_| laravel::abort(500))?;
    feedback(request, result)
}

pub fn props(entries: Option<Vec<Entry>>, now: i64) -> Option<Vec<Value>> {
    let entries = entries?;
    Some(entries.into_iter().map(|e|{
        let d=e.decision;
        let t=e.target;
        json!({"scan":t.scan.to_string(),"generation":t.generation.to_string(),"path":t.path,"advisory":t.advisory,
            "at":e.at,"status":d.status.code(),"reason":d.reason,"review":d.review.as_ref().map(|r|r.label()),"due":d.due(now)})
    }).collect())
}
