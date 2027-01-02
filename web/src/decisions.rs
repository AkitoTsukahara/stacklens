use crate::{database_path, now};
use laravel::prelude::*;
use serde_json::{Value, json};
use stacklens_app::decision::{self, Decision, Decisions, Entry, Error, Status, Target};
use stacklens_app::package_decision::{self, Store};
use stacklens_infra::{
    feeds::{
        composer::ComposerFeed,
        packages::{Npm, Packagist},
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

pub fn package_props(log: Option<&SqliteLog>, now: i64) -> Option<Vec<Value>> {
    let history = log
        .map(Store::package_decisions)
        .transpose()
        .ok()?
        .unwrap_or_default();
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

pub fn props(log: Option<&SqliteLog>, now: i64) -> Option<Vec<Value>> {
    let entries = log
        .map(Decisions::decisions)
        .transpose()
        .ok()?
        .unwrap_or_default();
    Some(entries.into_iter().map(|e|{
        let d=e.decision;
        let t=e.target;
        json!({"scan":t.scan.to_string(),"generation":t.generation.to_string(),"path":t.path,"advisory":t.advisory,
            "at":e.at,"status":d.status.code(),"reason":d.reason,"review":d.review.as_ref().map(|r|r.label()),"due":d.due(now)})
    }).collect())
}
