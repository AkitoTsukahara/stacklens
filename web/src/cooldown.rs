use crate::database_path;
use laravel::prelude::*;
use stacklens_app::cooldown::{Cooldown, Settings};
use stacklens_infra::sqlite::SqliteLog;

#[laravel::input]
struct Input {
    days: String,
    bypass: String,
}

pub async fn save(request: Request) -> laravel::Result<Redirect> {
    let Input { days, bypass } = request.parse::<Input>()?;
    let policy = days
        .parse::<u16>()
        .ok()
        .filter(|v| v.to_string() == days)
        .and_then(|days| Cooldown::new(days, bypass.parse::<bool>().ok()?))
        .ok_or_else(|| laravel::abort(422))?;
    let path = database_path();
    let saved = tokio::task::spawn_blocking(move || SqliteLog::open(&path?)?.save_cooldown(policy))
        .await
        .map_err(|_| laravel::abort(500))?;
    request.session()?.flash("cooldown_saved", saved.is_ok());
    Ok(Redirect::to("/").status(303))
}
