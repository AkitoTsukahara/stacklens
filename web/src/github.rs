use crate::database_path;
use laravel::prelude::*;
use serde_json::{Value, json};
use stacklens_app::github::data::{self, Data, History, HistoryStore, Source};
use stacklens_app::github::{self, Failure, Repositories, Slug};
use stacklens_infra::{github::GitHub, sqlite::SqliteLog};

#[laravel::input]
struct Input {
    action: String,
    value: String,
}
fn message(e: Failure) -> &'static str {
    match e {
        Failure::Authentication => "Missing, invalid or expired fine-grained token.",
        Failure::Permission => "Access denied. Check repository permissions and rate limits.",
        Failure::Unavailable => {
            "Unverified. Repository or feature unavailable, or access is restricted."
        }
        Failure::Disabled => "Feature disabled.",
        Failure::Transport => "GitHub request failed or rate limited.",
        Failure::Invalid => "Invalid repository, request or response.",
        Failure::Limit => "Response limit reached.",
        Failure::Storage => "Could not read or save GitHub history.",
        Failure::Inactive => "Select an active repository first.",
    }
}
pub async fn update(request: Request) -> laravel::Result<Redirect> {
    let Input { action, value } = request.parse::<Input>()?;
    let path = database_path();
    let token = request
        .header("authorization")
        .and_then(|s| s.strip_prefix("Bearer "))
        .unwrap_or_default()
        .to_owned();
    let result = tokio::task::spawn_blocking(move || -> github::Result<&'static str> {
        let id = || {
            value
                .parse::<i64>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or(Failure::Invalid)
        };
        match action.as_str() {
            "enable" => {
                let slug = Slug::parse(&value).ok_or(Failure::Invalid)?;
                SqliteLog::open(&path?)?.enable(&slug)?;
                Ok("Repository selected. No data fetched.")
            }
            "disable" => {
                let id = id()?;
                SqliteLog::open(&path?)?.disable(id)?;
                Ok("Access disabled. Saved results retained.")
            }
            "sbom" | "alerts" | "issues" => {
                let client = GitHub::new(token)?;
                let source = match action.as_str() {
                    "sbom" => Source::Sbom,
                    "issues" => Source::Issues,
                    _ => Source::Alerts,
                };
                let id = id()?;
                let mut db = SqliteLog::open(&path?)?;
                data::sync(&mut db, &client, id, source, crate::now()?)?;
                Ok("Saved GitHub snapshot.")
            }
            "verify" => {
                let remote = GitHub::new(token)?;
                let db = SqliteLog::open_read_only(&path?)?.ok_or(Failure::Inactive)?;
                github::verify(&db, &remote, id()?)?;
                Ok("Repository metadata accessible. Other permissions checked on sync.")
            }
            _ => Err(Failure::Invalid),
        }
    })
    .await
    .map_err(|_| laravel::abort(500))?;
    request.session()?.flash("github_failed", result.is_err());
    request
        .session()?
        .flash("github_message", result.unwrap_or_else(message).to_owned());
    Ok(Redirect::to("/").status(303))
}
pub fn props(log: &SqliteLog) -> github::Result<Vec<Value>> {
    log.repositories()?.into_iter().map(|r|{
        let sbom=history(log.history(r.id,Source::Sbom)?);
        let alerts=history(log.history(r.id,Source::Alerts)?);
        let issues=history(log.history(r.id,Source::Issues)?);
        Ok(json!({"issues":issues,"id":r.id.to_string(),"name":r.slug.name(),"active":r.active,"sbom":sbom,"alerts":alerts}))
    }).collect()
}
fn history(h: History) -> Value {
    let success = h.last.as_ref().map(|(at, _)| at);
    let rows=h.last.as_ref().map(|(_,data)|match data{
        Data::Sbom(items)=>items.iter().map(|p|json!({"key":p.key,"ecosystem":p.ecosystem,"name":p.name,"version":p.version})).collect::<Vec<_>>(),
        Data::Issues(items)=>items.iter().map(|i|json!({"number":i.number,"title":i.title,"createdAt":i.created_at,"isNew":i.is_new})).collect(),
        Data::Alerts(items)=>items.iter().map(|a|json!({"number":a.number,"manifest":a.manifest,"ecosystem":a.ecosystem,"name":a.name,"ids":a.ids,"state":a.state})).collect(),
    });
    json!({"attempted":h.attempted,"error":h.failure.map(message),"success":success,"rows":rows})
}
