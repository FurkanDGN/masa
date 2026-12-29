//! Links in an answer: a web address, or a file the agent named from its own folder.
use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::process::Command;

/// Opening one of these would run it.
const RUNS: [&str; 12] = [
    "app",
    "command",
    "tool",
    "terminal",
    "workflow",
    "scpt",
    "scptd",
    "applescript",
    "pkg",
    "mpkg",
    "dmg",
    "jar",
];

#[derive(Debug, PartialEq)]
pub enum Target {
    Web,
    File(PathBuf),
    Missing(PathBuf),
}

pub fn target(link: &str, folder: &Path) -> Target {
    let link = link.trim();
    let path = match link.strip_prefix("file://") {
        Some(rest) => rest.strip_prefix("localhost").unwrap_or(rest),
        None if link.contains("://") || link.starts_with("mailto:") => return Target::Web,
        None => link,
    };
    let decoded = decode(path);
    let mut found = [path, &decoded]
        .into_iter()
        .flat_map(|path| [path, without_place(path)])
        .map(|path| absolute(path, folder));
    match found.find(|path| path.exists()) {
        Some(path) => Target::File(path),
        None => Target::Missing(absolute(without_place(&decoded), folder)),
    }
}

fn absolute(path: &str, folder: &Path) -> PathBuf {
    let home = path.strip_prefix("~/").zip(std::env::home_dir());
    let path = match home {
        Some((rest, home)) => home.join(rest),
        None => folder.join(path),
    };
    path.components().collect()
}

/// Drops a line number: `a.rs:12:3` or `a.rs#L12`.
fn without_place(path: &str) -> &str {
    let mut path = path.split_once('#').map_or(path, |(path, _)| path);
    while let Some((rest, end)) = path.rsplit_once(':') {
        if end.is_empty() || !end.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
            break;
        }
        path = rest;
    }
    path
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut ix = 0;
    while ix < bytes.len() {
        let code = (bytes[ix] == b'%')
            .then(|| text.get(ix + 1..ix + 3))
            .flatten()
            .and_then(|code| u8::from_str_radix(code, 16).ok());
        out.push(code.unwrap_or(bytes[ix]));
        ix += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| text.into())
}

fn would_run(path: &Path) -> bool {
    let kind = path.extension().and_then(|kind| kind.to_str());
    let kind = kind.unwrap_or_default().to_lowercase();
    let marked = path
        .metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    marked || RUNS.contains(&kind.as_str())
}

/// Opens the file in its app, as text when it has none, and else shows where it is.
pub async fn open(path: PathBuf) -> bool {
    let ways: &[&[&str]] = match would_run(&path) {
        true => &[&["-R"]],
        false => &[&[], &["-t"], &["-R"]],
    };
    for way in ways {
        let done = Command::new("/usr/bin/open")
            .args(*way)
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if done.await.is_ok_and(|status| status.success()) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn finds_the_file_an_agent_named() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        let file = folder.join("düz metin.txt");
        fs::write(&file, "a").unwrap();
        for link in [
            "./düz metin.txt",
            "d%C3%BCz%20metin.txt",
            "düz metin.txt:12:3",
            "düz metin.txt#L4",
        ] {
            assert_eq!(target(link, folder), Target::File(file.clone()), "{link}");
        }
        let whole = format!("file://{}", file.display());
        assert_eq!(target(&whole, Path::new("/")), Target::File(file.clone()));
        assert_eq!(target("https://a.b/c.txt", folder), Target::Web);
        let missing = Target::Missing(folder.join("yok.txt"));
        assert_eq!(target("./yok.txt", folder), missing);
    }

    #[test]
    fn a_program_is_shown_and_not_run() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("a");
        fs::write(&script, "").unwrap();
        assert!(!would_run(&script));
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(would_run(&script));
        assert!(would_run(Path::new("/x/Kur.command")));
        assert!(!would_run(dir.path()));
    }
}
