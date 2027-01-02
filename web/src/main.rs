#![forbid(unsafe_code)]

use std::{fs::File, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if !args.is_empty() && !matches!(args[0].as_str(), "backup" | "backups" | "restore") {
        return app::configure().run();
    }
    // Also guard direct development runs without the distribution launcher.
    let Ok(_lock) = File::open("storage").and_then(|dir| {
        dir.try_lock()?;
        Ok(dir)
    }) else {
        eprintln!(
            "Cannot lock storage. Stop StackLens with Ctrl+C and check directory permissions."
        );
        return ExitCode::FAILURE;
    };
    if args.is_empty() {
        app::configure().run()
    } else {
        app::backup::command(&args)
    }
}
