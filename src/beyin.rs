use crate::model::Note;
use crate::texts::to_user;
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::process::Command;

// Beyin accepts a fixed list of client names; "openbot" is its CLI client.
const CLIENT: &str = "openbot";
const MAX_QUERY_CHARS: usize = 2000;

#[derive(Deserialize)]
struct ContextReply {
    #[serde(default)]
    records: Vec<Note>,
}

pub fn is_vault(path: &Path) -> bool {
    path.join("beyin.py").is_file()
}

/// Finder's PATH resolves `python3` to Apple's older build.
fn python() -> PathBuf {
    ["/opt/homebrew/bin/python3", "/usr/local/bin/python3"]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.exists())
        .unwrap_or_else(|| "python3".into())
}

async fn run(vault: &Path, args: &[String]) -> Result<Vec<u8>> {
    let mut command = Command::new(python());
    command.arg("beyin.py").args(args).current_dir(vault);
    let output = crate::output(&mut command);
    let output = tokio::time::timeout(Duration::from_secs(20), output)
        .await
        .context(to_user::NOTES_SLOW)?
        .context(to_user::NOTES_NOT_RUN)?;
    if !output.status.success() {
        let text = if output.stderr.is_empty() {
            output.stdout
        } else {
            output.stderr
        };
        let text = String::from_utf8_lossy(&text);
        bail!(to_user::notes_error(&reason(&text)));
    }
    Ok(output.stdout)
}

fn reason(said: &str) -> String {
    let told = serde_json::from_str::<serde_json::Value>(said.trim()).ok();
    let told = told.and_then(|told| Some(told["message"].as_str()?.to_string()));
    let told = told.unwrap_or_else(|| said.trim().into());
    told.chars().take(400).collect()
}

pub async fn context(vault: &Path, query: &str) -> Result<Vec<Note>> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let query: String = query.chars().take(MAX_QUERY_CHARS).collect();
    let args = [
        "context",
        "--harness",
        CLIENT,
        "--compact-json",
        "--strip-fillers",
        "--limit",
        "3",
        "--budget-chars",
        "2500",
        "--",
        &query,
    ]
    .map(String::from);
    let reply: ContextReply =
        serde_json::from_slice(&run(vault, &args).await?).context(to_user::NOTES_UNREADABLE)?;
    let records = reply.records.into_iter();
    Ok(records.filter(|note| says_something(&note.text)).collect())
}

/// A note with nothing but headings only takes up room.
fn says_something(text: &str) -> bool {
    let mut lines = text.lines().map(str::trim);
    lines.any(|line| !line.is_empty() && !line.starts_with('#') && line != "---")
}

pub async fn save(vault: &Path, event_id: &str, summary: &str, notes: &[Note]) -> Result<()> {
    let mut args = vec![
        "receipt".into(),
        "--harness".into(),
        CLIENT.into(),
        format!("--event-id={event_id}"),
        format!("--summary={summary}"),
    ];
    if notes.is_empty() {
        args.push("--evidence=none".into());
        args.push(format!("--reason={}", to_user::SAVED_FROM_CHAT));
    } else {
        args.extend(notes.iter().map(|n| format!("--ref={}", n.source)));
    }
    run(vault, &args).await.map(drop)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub path: PathBuf,
    pub event_id: String,
    pub job: Option<String>,
    pub title: String,
    pub text: String,
    pub at: u64,
}

pub fn saved(vault: &Path) -> Vec<Saved> {
    let files = std::fs::read_dir(vault.join("receipts"));
    let files = files.into_iter().flatten().filter_map(|entry| {
        let path = entry.ok()?.path();
        let at = path.metadata().ok()?.modified().ok()?;
        let at = at.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64;
        parse(path.clone(), &std::fs::read_to_string(&path).ok()?, at)
    });
    let mut saved: Vec<_> = files.collect();
    saved.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.path.cmp(&b.path)));
    saved
}

fn parse(path: PathBuf, file: &str, at: u64) -> Option<Saved> {
    let (head, body) = file.strip_prefix("---\n")?.split_once("\n---\n")?;
    let head: serde_json::Value = serde_json::from_str(head).ok()?;
    let event_id = head["event_id"].as_str()?.to_string();
    let question = body.find(to_user::QUESTION);
    let text = body[question.unwrap_or(0)..].trim().to_string();
    let title = text.lines().next().unwrap_or_default();
    let title = title.strip_prefix(to_user::QUESTION).unwrap_or(title);
    let title = title.trim().to_string();
    let job = event_id.strip_prefix("masa-");
    let job = job
        .and_then(|id| id.rsplitn(3, '-').nth(2))
        .map(String::from);
    Some(Saved {
        path,
        job,
        title,
        text,
        at,
        event_id,
    })
}

const RELEASES: &str = "https://api.github.com/repos/avenoxai/avenoxbeyin/releases/latest";
const DOWNLOADS: &str = "https://github.com/avenoxai/avenoxbeyin/releases/download/";

pub fn find_installed() -> Option<PathBuf> {
    newest_vault(&dirs::data_dir()?.join("beyin-v3"))
}

fn newest_vault(records: &Path) -> Option<PathBuf> {
    #[derive(Deserialize)]
    struct Record {
        vault: PathBuf,
    }
    std::fs::read_dir(records)
        .ok()?
        .filter_map(|entry| {
            let path = entry.ok()?.path().join("last-update.json");
            let updated = path.metadata().ok()?.modified().ok()?;
            let record: Record = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
            is_vault(&record.vault).then_some((updated, record.vault))
        })
        .max()
        .map(|(_, vault)| vault)
}

pub async fn install() -> Result<PathBuf> {
    let vault = dirs::home_dir().context(to_user::NO_HOME)?.join("Beynim");
    let occupied = std::fs::read_dir(&vault).is_ok_and(|mut files| files.next().is_some());
    if occupied {
        bail!(to_user::NOTES_FOLDER_TAKEN);
    }
    const NEW_ENOUGH: &str = "import sys; sys.exit(sys.version_info < (3, 11))";
    let supported = crate::output(Command::new(python()).args(["-c", NEW_ENOUGH]))
        .await
        .is_ok_and(|output| output.status.success());
    if !supported {
        bail!(to_user::PYTHON_NEEDED);
    }

    let temp = tempfile::tempdir()?;
    let zip = temp.path().join("beyin.zip");
    let package = temp.path().join("paket");
    std::fs::write(&zip, download().await?)?;
    let mut ditto = Command::new("/usr/bin/ditto");
    let unpacked = crate::output(ditto.arg("-xk").args([&zip, &package])).await?;
    let installer = find_installer(&package).filter(|_| unpacked.status.success());
    let installer = installer.context(to_user::PACKAGE_UNREADABLE)?;

    std::fs::create_dir_all(&vault).context(to_user::NOTES_FOLDER_FAILED)?;
    let mut command = Command::new(python());
    command.arg(installer).arg("--vault").arg(&vault);
    let output = crate::output(&mut command);
    let output = tokio::time::timeout(Duration::from_secs(180), output)
        .await
        .context(to_user::INSTALL_TOO_LONG)??;
    if !output.status.success() || !is_vault(&vault) {
        std::fs::remove_dir(&vault).ok();
        let text = String::from_utf8_lossy(&output.stderr);
        let text: String = text.trim().chars().take(400).collect();
        bail!(to_user::notes_not_installed(&text));
    }
    Ok(vault)
}

fn find_installer(package: &Path) -> Option<PathBuf> {
    let nested = std::fs::read_dir(package).ok()?.flatten().map(|e| e.path());
    std::iter::once(package.to_path_buf())
        .chain(nested)
        .map(|dir| dir.join("scripts/install_v3.py"))
        .find(|path| path.is_file())
}

async fn download() -> Result<Vec<u8>> {
    #[derive(Deserialize)]
    struct Release {
        tag_name: String,
    }
    let client = reqwest::Client::builder()
        .user_agent("masa")
        .timeout(Duration::from_secs(60))
        .build()?;
    let get = async |url: &str| -> reqwest::Result<Vec<u8>> {
        let response = client.get(url).send().await?.error_for_status()?;
        Ok(response.bytes().await?.to_vec())
    };
    let release: Release =
        serde_json::from_slice(&get(RELEASES).await.context(to_user::VERSION_UNKNOWN)?)
            .context(to_user::VERSION_UNKNOWN)?;
    let tag = release.tag_name;
    let version = tag.strip_prefix('v').unwrap_or(&tag);
    if !version.chars().all(|c| c.is_ascii_digit() || c == '.') {
        bail!(to_user::odd_version(&tag));
    }
    let url = format!("{DOWNLOADS}{tag}/beyin-v3-{version}.zip");
    let zip = get(&url).await.context(to_user::DOWNLOAD_FAILED)?;
    let expected = get(&format!("{url}.sha256"))
        .await
        .context(to_user::DOWNLOAD_FAILED)?;
    if !matches_checksum(&zip, &expected) {
        bail!(to_user::PACKAGE_BROKEN);
    }
    Ok(zip)
}

fn matches_checksum(file: &[u8], checksum_file: &[u8]) -> bool {
    let actual: String = Sha256::digest(file)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    String::from_utf8_lossy(checksum_file)
        .split_whitespace()
        .next()
        .is_some_and(|expected| expected.eq_ignore_ascii_case(&actual))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_message_without_words_looks_for_nothing() {
        let nowhere = Path::new("/yok");
        assert!(context(nowhere, " \n").await.unwrap().is_empty());
        assert_eq!(
            reason("{\"error\":\"X\",\"message\":\"Kilitli\"}\n"),
            "Kilitli"
        );
        assert_eq!(reason("bozuk"), "bozuk");
        assert!(!says_something("# Başlık\n\n## Alt\n"));
        assert!(says_something("# Başlık\nsöz"));
    }
    use std::fs;

    #[test]
    fn finds_a_recorded_vault_and_skips_deleted_ones() {
        let dir = tempfile::tempdir().unwrap();
        let (records, vault) = (dir.path().join("records"), dir.path().join("kasa"));
        for (name, path) in [("a", &vault), ("b", &dir.path().join("silinmis"))] {
            fs::create_dir_all(records.join(name)).unwrap();
            let record = serde_json::json!({ "vault": path, "operations": [1] });
            fs::write(
                records.join(name).join("last-update.json"),
                record.to_string(),
            )
            .unwrap();
        }
        assert_eq!(newest_vault(&records), None);
        fs::create_dir(&vault).unwrap();
        fs::write(vault.join("beyin.py"), "").unwrap();
        assert_eq!(newest_vault(&records), Some(vault));
    }

    #[test]
    fn saved_notes_are_listed_with_their_question_and_chat() {
        let vault = tempfile::tempdir().unwrap();
        let receipts = vault.path().join("receipts");
        fs::create_dir(&receipts).unwrap();
        let body = to_user::saved_answer("Kaç gün?", crate::model::Provider::Claude, "Üç.");
        let text =
            format!("---\n{{\n  \"event_id\": \"masa-1a-2b-0-1\"\n}}\n---\nNeden\n\n{body}\n");
        fs::write(receipts.join("x.md"), text).unwrap();
        fs::write(receipts.join("bozuk.md"), "---").unwrap();
        let saved = saved(vault.path());
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].title, "Kaç gün?");
        assert_eq!(saved[0].text, body);
        assert_eq!(saved[0].job.as_deref(), Some("1a-2b"));
    }

    #[test]
    fn a_changed_package_fails_the_checksum() {
        let sum = b"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  beyin.zip\n";
        assert!(matches_checksum(b"abc", sum));
        assert!(!matches_checksum(b"abd", sum));
        assert!(!matches_checksum(b"abc", b""));
    }
}
