use laravel::prelude::*;
use serde_json::{Value, json};
use stacklens_app::backup::{Archive, Error, Id, restore};
use stacklens_infra::backup::LocalArchive;
use std::process::ExitCode;

fn timestamp() -> Result<i64, Error> {
    crate::now().map_err(|_| Error::Storage)
}

fn run(args: &[String]) -> Result<(), Error> {
    let dir = std::env::current_dir().map_err(|_| Error::Storage)?;
    let store = LocalArchive::new(&dir.join("storage/stacklens.sqlite"))?;
    match args {
        [cmd] if cmd == "backup" => println!("{}", store.save(timestamp()?)?.label()),
        [cmd] if cmd == "backups" => {
            let ids = store.list()?;
            if ids.is_empty() {
                println!("No backups found.")
            }
            for id in ids {
                println!("{}", id.label())
            }
        }
        [cmd, label, confirm] if cmd == "restore" && confirm == "--confirm" => {
            let id = Id::parse(label).ok_or(Error::Invalid)?;
            if let Some(previous) = restore(&store, &id, timestamp()?)? {
                println!("Previous database saved as {previous}");
            }
            println!(
                "Restored {}. Restart StackLens and check your history.",
                id.label()
            );
        }
        _ => return Err(Error::Invalid),
    }
    Ok(())
}
pub fn command(args: &[String]) -> ExitCode {
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!(
                "{}",
                match error {
                    Error::Empty => "No saved data. Scan the device first.",
                    Error::Busy =>
                        "Storage is busy. Stop StackLens and retry. Do not delete SQLite journal files.",
                    Error::KeyMismatch =>
                        "Application key mismatch. Check the original data folder and backup.",
                    Error::Invalid =>
                        "Invalid command or unsafe data. Check permissions and backup ID with 'stacklens backups'. Usage: stacklens restore ID --confirm",
                    Error::Storage =>
                        "Could not access storage. Check free disk space and file permissions.",
                }
            );
            ExitCode::FAILURE
        }
    }
}

fn archive(path: Result<std::path::PathBuf, crate::HistoryError>) -> Result<LocalArchive, Error> {
    let path = path.map_err(|_| Error::Storage)?;
    let dir = std::env::current_dir().map_err(|_| Error::Storage)?;
    let expected = dir.join("storage/stacklens.sqlite");
    let storage = path.parent().ok_or(Error::Invalid)?;
    if path.file_name() != expected.file_name()
        || storage.canonicalize().map_err(|_| Error::Storage)?
            != dir
                .join("storage")
                .canonicalize()
                .map_err(|_| Error::Storage)?
    {
        return Err(Error::Invalid);
    }
    LocalArchive::new(&expected)
}
pub async fn props() -> Value {
    let path = crate::database_path();
    let result = tokio::task::spawn_blocking(move || {
        let store = archive(path)?;
        let ids = store.list()?;
        Ok::<_, Error>(
            json!({"packaged":store.packaged,"ids":ids.iter().map(Id::label).collect::<Vec<_>>()}),
        )
    })
    .await;
    match result {
        Ok(Ok(data)) => data,
        _ => Value::Null,
    }
}

pub async fn save(request: Request) -> laravel::Result<Redirect> {
    let path = crate::database_path();
    let result = tokio::task::spawn_blocking(move || archive(path)?.save(timestamp()?))
        .await
        .map_err(|_| laravel::abort(500))?;
    request.session()?.flash(
        "backup_result",
        match &result {
            Ok(id) => id.label(),
            Err(Error::Empty) => "empty",
            Err(_) => "failed",
        }
        .to_owned(),
    );
    Ok(Redirect::to("/").status(303))
}
