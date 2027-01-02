//! macOS Standard Additions returns a folder path without enumerating its contents.
use std::{process::Command, sync::Mutex};

static DIALOG: Mutex<()> = Mutex::new(());
const CHOOSE: &str = r#"
try
    activate
    return POSIX path of (choose folder with prompt "StackLens")
on error number -128
    return ""
end try
"#;

#[derive(Debug, PartialEq)]
pub enum Selection {
    Folder(String),
    Cancelled,
    Unavailable,
}

pub fn choose_folder() -> Selection {
    if !cfg!(target_os = "macos") {
        return Selection::Unavailable;
    }
    let Ok(_guard) = DIALOG.try_lock() else {
        return Selection::Unavailable;
    };
    // Neither request data nor the selected path is ever part of a command.
    match Command::new("/usr/bin/osascript")
        .env_clear()
        .args(["-e", CHOOSE])
        .output()
    {
        Ok(out) if out.status.success() => parse(out.stdout),
        _ => Selection::Unavailable,
    }
}

fn parse(bytes: Vec<u8>) -> Selection {
    let Ok(text) = String::from_utf8(bytes) else {
        return Selection::Unavailable;
    };
    match text.strip_suffix('\n') {
        Some("") => Selection::Cancelled,
        Some(path) if path.starts_with('/') && !path.chars().any(char::is_control) => {
            Selection::Folder(
                path.strip_suffix('/')
                    .filter(|p| !p.is_empty())
                    .unwrap_or(path)
                    .into(),
            )
        }
        _ => Selection::Unavailable,
    }
}

#[test]
fn keeps_names_and_distinguishes_cancel_from_invalid_output() {
    assert_eq!(parse(b"\n".to_vec()), Selection::Cancelled);
    assert_eq!(
        parse("/demo/開発 'a' /\n".as_bytes().to_vec()),
        Selection::Folder("/demo/開発 'a' ".into())
    );
    for bytes in [
        vec![],
        vec![255],
        b"relative\n".to_vec(),
        b"/a\nb/\n".to_vec(),
    ] {
        assert_eq!(parse(bytes), Selection::Unavailable);
    }
}
