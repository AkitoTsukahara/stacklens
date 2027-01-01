use super::read;
use stacklens_app::projects::Selection;
use stacklens_domain::advisory::Version;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn home() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("HOME")?);
    path.is_absolute().then(|| path.canonicalize().ok())?
}
fn installed(home: &Path, dir: &str, tool: &str) -> Result<Vec<(String, PathBuf)>, ()> {
    let mut root = home.to_owned();
    for part in dir.split('/') {
        root.push(part);
        match root.symlink_metadata() {
            Ok(m) if m.is_dir() => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            _ => return Err(()),
        }
    }
    let mut out = vec![];
    for (i, entry) in fs::read_dir(root).map_err(|_| ())?.enumerate() {
        if i >= 256 {
            return Err(());
        }
        let e = entry.map_err(|_| ())?;
        let Some(name) = e.file_name().to_str().and_then(Selection::selector) else {
            continue;
        };
        if Version::parse(&name).is_none() || !e.file_type().map_err(|_| ())?.is_dir() {
            continue;
        }
        let bin = e.path().join("bin");
        if !bin.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            continue;
        }
        let path = bin.join(tool);
        if path.symlink_metadata().is_ok_and(|m| m.is_file()) {
            out.push((name, e.path()))
        }
    }
    out.sort();
    Ok(out)
}
const NVM: &str = ".nvm/versions/node";
pub(crate) fn nvm_prefixes() -> Result<Vec<PathBuf>, ()> {
    let Some(home) = home() else {
        return Ok(vec![]);
    };
    installed(&home, NVM, "node").map(|pairs| pairs.into_iter().map(|(_, p)| p).collect())
}

pub fn collect(root: &Path) -> Vec<Selection> {
    inspect(root, home().as_deref())
}
fn inspect(root: &Path, home: Option<&Path>) -> Vec<Selection> {
    let mut out = vec![];
    let mut cache = std::collections::BTreeMap::new();
    for (file, manager) in [
        ("mise.toml", "mise"),
        (".mise.toml", "mise"),
        (".tool-versions", "asdf (shared file)"),
        (".nvmrc", "nvm"),
    ] {
        let text = match read(&root.join(file), 64 * 1024) {
            Err("Missing") => continue,
            Ok(bytes) => String::from_utf8(bytes).unwrap_or_default(),
            Err(_) => String::new(),
        };
        let mut add = |tool: &str, value: &str| {
            if out.len() >= 128 {
                return;
            }
            let dir = match file {
                ".nvmrc" => NVM.into(),
                ".tool-versions" => format!(
                    ".asdf/installs/{}",
                    if tool == "node" { "nodejs" } else { "php" }
                ),
                _ => format!(".local/share/mise/installs/{tool}"),
            };
            let found = cache
                .entry(dir.clone())
                .or_insert_with(|| home.ok_or(()).and_then(|h| installed(h, &dir, tool)));
            out.push(Selection {
                file: file.into(),
                manager: manager.into(),
                tool: tool.into(),
                requested: Selection::selector(value),
                installed: found.iter().flatten().map(|(v, _)| v.clone()).collect(),
                incomplete: found.is_err(),
            })
        };
        match file {
            ".nvmrc" => add("node", text.trim()),
            ".tool-versions" if !text.trim().is_empty() => {
                for line in text.lines() {
                    let mut parts = line
                        .split('#')
                        .next()
                        .unwrap_or_default()
                        .split_whitespace();
                    let tool = match parts.next() {
                        Some("php") => "php",
                        Some("nodejs" | "node") => "node",
                        _ => continue,
                    };
                    let mut args = parts.peekable();
                    if args.peek().is_none() {
                        add(tool, "")
                    }
                    for value in args {
                        add(tool, value)
                    }
                }
            }
            _ => {
                let Ok(config) = text.parse::<toml::Table>() else {
                    add("Unknown", "");
                    continue;
                };
                if text.trim().is_empty() {
                    add("Unknown", "");
                    continue;
                }
                let Some(tools) = config.get("tools") else {
                    continue;
                };
                if !tools.is_table() {
                    add("Unknown", "");
                    continue;
                }
                for tool in ["php", "node"] {
                    if let Some(value) = tools.get(tool) {
                        match value.as_array() {
                            Some(list) if !list.is_empty() => {
                                for v in list {
                                    add(tool, v.as_str().unwrap_or_default())
                                }
                            }
                            _ => add(tool, value.as_str().unwrap_or_default()),
                        }
                    }
                }
            }
        }
    }
    if out.len() == 128 {
        out.push(Selection {
            file: "Scan limit reached".into(),
            incomplete: true,
            ..Default::default()
        })
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    use stacklens_app::projects::Resolution::*;
    #[test]
    fn static_only_and_ordered() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        for dir in [
            ".local/share/mise/installs/node/20.0.0",
            ".local/share/mise/installs/node/20.1.0",
            ".asdf/installs/nodejs/18.0.0",
            ".nvm/versions/node/v22.1.2",
        ] {
            let bin = root.join(dir).join("bin");
            fs::create_dir_all(&bin).unwrap();
            fs::write(bin.join("node"), "exit 1").unwrap();
        }
        fs::write(
            root.join("mise.toml"),
            r#"[tools]
node=["20","20.0.0","19.1.1"]
php="{{ secret }}"
[env]
TOKEN="private"
[hooks]
enter="touch marker""#,
        )
        .unwrap();
        fs::write(
            root.join(".tool-versions"),
            "nodejs 18.0.0 17.0.0 system # private",
        )
        .unwrap();
        fs::write(root.join(".nvmrc"), "v22.1.2").unwrap();
        let rows = inspect(&root, Some(&root));
        assert_eq!(
            rows.iter().map(Selection::resolution).collect::<Vec<_>>(),
            [
                Unsupported,
                Ambiguous,
                Observed,
                Missing,
                Observed,
                Missing,
                Unsupported,
                Observed
            ]
        );
        assert!(!format!("{rows:?}").contains("private"));
        assert!(!root.join("marker").exists());
        assert_eq!(installed(&root, NVM, "node").unwrap()[0].0, "22.1.2");
        for (s, expected) in [("lts/*", Unsupported), ("23", Missing), ("22.1", Partial)] {
            fs::write(root.join(".nvmrc"), s).unwrap();
            assert_eq!(
                inspect(&root, Some(&root)).last().unwrap().resolution(),
                expected
            )
        }
    }
}
