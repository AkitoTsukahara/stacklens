use crate::database_path;
use laravel::prelude::*;
use serde_json::{Value, json};
use stacklens_app::github::data::{self, Data, History, HistoryStore, Source};
use stacklens_app::github::registry::{self, Permission};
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
        Failure::Pending => "GitHub is still preparing the package list. Retry later.",
        Failure::Expired => "The temporary package list expired. Request it again.",
        Failure::Transport => "GitHub request failed or rate limited.",
        Failure::Invalid => "Invalid repository, request or response.",
        Failure::Limit => "Response limit reached.",
        Failure::Storage => "Could not read or save GitHub history.",
        Failure::Inactive => "Select an active repository first.",
    }
}
#[laravel::input]
struct ListInput {
    page: String,
}

fn bearer(request: &Request) -> String {
    request
        .header("authorization")
        .and_then(|s| s.strip_prefix("Bearer "))
        .unwrap_or_default()
        .to_owned()
}

fn response(payload: Value) -> laravel::http::Response {
    laravel::http::Response::new(payload.to_string())
        .with_header("content-type", "application/json")
        .with_header("x-content-type-options", "nosniff")
}

pub async fn repositories(request: Request) -> laravel::Result<laravel::http::Response> {
    let input = request.parse::<ListInput>()?;
    let number = input
        .page
        .parse::<u32>()
        .ok()
        .filter(|n| n.to_string() == input.page && (1..=1000).contains(n))
        .ok_or_else(|| laravel::abort(422))?;
    let token = bearer(&request);
    let result =
        tokio::task::spawn_blocking(move || github::candidates(&GitHub::new(token)?, number))
            .await
            .map_err(|_| laravel::abort(500))?;
    let payload = match result {
        Ok(page) => {
            let rows = page
                .rows
                .into_iter()
                .map(|r| {
                    json!({
                        "name": r.slug.name(),
                        "private": r.private,
                        "archived": r.archived,
                        "hasIssues": r.has_issues
                    })
                })
                .collect::<Vec<_>>();
            json!({"rows":rows,"more":page.more})
        }
        Err(e) => json!({"error":message(e)}),
    };
    Ok(response(payload))
}
// Respond with a short result per operation. Refresh the dashboard once after
// the batch, without placing credentials or transient candidates in Inertia.
pub async fn sync(request: Request) -> laravel::Result<laravel::http::Response> {
    let Input { action, value } = request.parse::<Input>()?;
    let source = match action.as_str() {
        "issues" => Source::Issues,
        "sbom" => Source::Sbom,
        "alerts" => Source::Alerts,
        _ => return Err(laravel::abort(422)),
    };
    let id = value
        .parse::<i64>()
        .ok()
        .filter(|n| *n > 0 && n.to_string() == value)
        .ok_or_else(|| laravel::abort(422))?;
    let token = bearer(&request);
    let path = database_path();
    let result = tokio::task::spawn_blocking(move || -> github::Result<()> {
        let client = GitHub::new(token)?;
        let path = path?;
        let read = SqliteLog::open_read_only(&path)?.ok_or(Failure::Inactive)?;
        github::selected(&read, id)?;
        drop(read);
        data::sync(
            &mut SqliteLog::open(&path)?,
            &client,
            id,
            source,
            crate::now()?,
        )
    })
    .await
    .map_err(|_| laravel::abort(500))?;
    let stop = matches!(
        result,
        Err(Failure::Storage | Failure::Authentication | Failure::Transport)
    );
    Ok(response(
        json!({"error":result.err().map(message),"stop":stop}),
    ))
}

#[laravel::input]
struct Lookup {
    repo: String,
    ecosystem: String,
    name: String,
    observed: String,
}
pub async fn versions(request: Request) -> laravel::Result<laravel::http::Response> {
    use stacklens_infra::feeds::registry::PublicRegistry;
    use std::cmp::Ordering;
    if request.header("authorization").is_some() {
        return Err(laravel::abort(422));
    }
    let input = request.parse::<Lookup>()?;
    let id = input
        .repo
        .parse::<i64>()
        .ok()
        .filter(|n| *n > 0 && n.to_string() == input.repo)
        .ok_or_else(|| laravel::abort(422))?;
    let versions = serde_json::from_str::<Vec<String>>(&input.observed)
        .ok()
        .filter(|v| !v.is_empty() && v.len() <= 1024 && v.iter().all(|s| s.len() <= 512))
        .ok_or_else(|| laravel::abort(422))?;
    let path = database_path();
    let result = tokio::task::spawn_blocking(move || -> github::Result<_> {
        let package =
            registry::Package::parse(&input.ecosystem, &input.name).ok_or(Failure::Invalid)?;
        let log = SqliteLog::open_read_only(&path?)?.ok_or(Failure::Permission)?;
        registry::lookup(log, &PublicRegistry, id, package, &versions)
    })
    .await
    .map_err(|_| laravel::abort(500))?;
    let payload = match result {
        Ok(result) => {
            let states = result
                .comparisons
                .iter()
                .map(|comparison| match comparison {
                    Some(Ordering::Less) => "behind",
                    Some(Ordering::Equal) => "same",
                    Some(Ordering::Greater) => "ahead",
                    None => "unknown",
                })
                .collect::<Vec<_>>();
            json!({"latest":result.latest,"states":states})
        }
        Err(Failure::Permission) => json!({"error":"disabled"}),
        Err(Failure::Transport) => json!({"error":"network"}),
        Err(_) => json!({"error":"unavailable"}),
    };
    Ok(response(payload))
}

pub async fn update(request: Request) -> laravel::Result<Redirect> {
    let Input { action, value } = request.parse::<Input>()?;
    let path = database_path();
    let token = bearer(&request);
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
            "select_many" => {
                let names =
                    serde_json::from_str::<Vec<String>>(&value).map_err(|_| Failure::Invalid)?;
                github::select_many(&mut SqliteLog::open(&path?)?, &names)?;
                Ok("Selected repositories saved.")
            }
            "registry" => {
                let allow = match value.as_str() {
                    "allow" => true,
                    "deny" => false,
                    _ => return Err(Failure::Invalid),
                };
                SqliteLog::open(&path?)?.allow_registry(allow)?;
                Ok("Registry preference saved.")
            }
            "remove" => {
                let id = id()?;
                SqliteLog::open(&path?)?.remove_from_list(id)?;
                Ok("Removed from this list. Local history retained.")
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
        Data::Sbom(items)=>items.iter().map(|p|json!({"key":p.key,"registry":registry::Package::parse(&p.ecosystem,&p.name).map(|p|match p.registry(){
            registry::Registry::Npm=>"registry.npmjs.org",registry::Registry::Packagist=>"repo.packagist.org"
        }),"ecosystem":p.ecosystem,"name":p.name,"version":p.version})).collect::<Vec<_>>(),
        Data::Issues(items)=>items.iter().map(|i|json!({"number":i.number,"title":i.title,"createdAt":i.created_at,"isNew":i.is_new})).collect(),
        Data::Alerts(items)=>items.iter().map(|a|json!({"number":a.number,"manifest":a.manifest,"ecosystem":a.ecosystem,"name":a.name,"ids":a.ids,"state":a.state})).collect(),
    });
    json!({"attempted":h.attempted,"error":h.failure.map(message),"success":success,"rows":rows})
}
