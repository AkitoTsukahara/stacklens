use crate::{database_path, now};
use laravel::prelude::*;
use serde_json::{Value, json};
use stacklens_app::decision::{self, Decision, Decisions, Entry, Error, Status, Target};
use stacklens_infra::{feeds::composer::ComposerFeed, sqlite::SqliteLog};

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
