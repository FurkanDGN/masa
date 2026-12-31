//! What Masa waits for after an agent has finished: it looks, and wakes the agent up.
use crate::agents::{Group, search_path};
use crate::model::{Provider, now_millis};
use crate::texts::to_model;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::process::Command;

const LOOK: Duration = Duration::from_secs(2 * 60);
const WORK: Duration = Duration::from_secs(2 * 60 * 60);
/// Milliseconds after a limit starts over; and until the next try when it should have already.
const LIMIT_SLACK: u64 = 5 * 1000;
const LIMIT_RETRY: u64 = 5 * 60 * 1000;
/// Longest output, in characters, an agent wakes up with.
const OUTPUT: usize = 6000;

/// With a command and a pace it looks until the command succeeds; with only a command it runs
/// once in the background; with only a time it wakes the agent then.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Watch {
    pub id: String,
    pub job: String,
    pub agent: Provider,
    pub reason: String,
    pub folder: PathBuf,
    pub command: Option<String>,
    /// Seconds between two looks.
    pub every: Option<u64>,
    /// Local time of day, like 09:00.
    pub at: Option<String>,
    pub repeat: bool,
    pub due: u64,
    /// Not set by the agent: it was cut short by a limit and goes on at `due`.
    #[serde(default)]
    pub limit: bool,
    /// The background command has been started.
    #[serde(default)]
    pub started: bool,
    /// What to wake the agent with, once there is something.
    #[serde(default)]
    pub found: Option<String>,
}

impl Watch {
    /// `resets` is in seconds since 1970.
    pub fn for_limit(job: &str, agent: Provider, reason: &str, resets: u64) -> Self {
        let now = now_millis();
        let due = match resets.saturating_mul(1000) {
            at if at > now => at + LIMIT_SLACK,
            _ => now + LIMIT_RETRY,
        };
        Self {
            id: format!("limit-{job}-{}", agent.program()),
            job: job.into(),
            agent,
            reason: reason.into(),
            folder: PathBuf::new(),
            command: None,
            every: None,
            at: None,
            repeat: false,
            due,
            limit: true,
            started: false,
            found: None,
        }
    }

    pub fn is_background(&self) -> bool {
        self.command.is_some() && self.every.is_none() && self.at.is_none()
    }

    /// Checks what the agent asked for and sets the first time.
    pub fn plan(&mut self) -> Result<()> {
        let least = match (&self.command, self.repeat) {
            (Some(_), _) => 30,
            (None, true) => 300,
            (None, false) => 60,
        };
        if self.every.is_some_and(|every| every < least) {
            bail!(to_model::watch_too_often(least));
        }
        if self.command.is_none() && self.every.is_none() && self.at.is_none() {
            bail!(to_model::WATCH_WHAT);
        }
        self.due = self.next().context(to_model::WATCH_TIME)?;
        Ok(())
    }

    fn next(&self) -> Option<u64> {
        match (&self.at, self.every) {
            (Some(at), _) => next_at(at, now_millis() / 1000).map(|at| at * 1000),
            (None, Some(every)) => Some(now_millis() + every * 1000),
            (None, None) => Some(0),
        }
    }

    pub async fn look(&self) -> (i32, String) {
        let limit = if self.is_background() { WORK } else { LOOK };
        let command = self.command.as_deref().unwrap_or_default();
        shell(command, &self.folder, limit).await
    }

    /// Takes in one look. The watch either has something now or waits for its next time.
    pub fn looked(&mut self, code: i32, output: String) {
        if self.is_background() {
            self.found = Some(to_model::background_done(code, &output));
        } else if code == 0 {
            self.found = Some(output);
        } else {
            self.due = self.next().unwrap_or(u64::MAX);
        }
    }

    /// After the agent has been told. False when the watch is over.
    pub fn goes_on(&mut self) -> bool {
        self.found = None;
        self.due = self.next().unwrap_or(u64::MAX);
        self.repeat && !self.is_background()
    }

    fn file(&self, root: &Path) -> PathBuf {
        file(root, &self.id)
    }

    pub fn add(&self, root: &Path) -> Result<()> {
        fs::create_dir_all(folder(root))?;
        let file = self.file(root);
        let temp = file.with_extension("tmp");
        fs::write(&temp, serde_json::to_vec_pretty(self)?)?;
        Ok(fs::rename(temp, file)?)
    }

    /// Someone may have ended the watch meanwhile; then it stays ended.
    pub fn update(&self, root: &Path) -> Result<()> {
        match self.file(root).exists() {
            true => self.add(root),
            false => Ok(()),
        }
    }
}

fn folder(root: &Path) -> PathBuf {
    root.join("izle")
}

fn file(root: &Path, id: &str) -> PathBuf {
    folder(root).join(format!("{id}.json"))
}

pub fn all(root: &Path) -> Vec<Watch> {
    let entries = fs::read_dir(folder(root)).into_iter().flatten().flatten();
    let files = entries.map(|entry| entry.path());
    let files = files.filter(|path| path.extension().is_some_and(|e| e == "json"));
    let mut all: Vec<Watch> = files
        .filter_map(|path| serde_json::from_slice(&fs::read(path).ok()?).ok())
        .collect();
    all.sort_by(|a, b| a.id.cmp(&b.id));
    all
}

pub fn end(root: &Path, id: &str) {
    if all(root).iter().any(|watch| watch.id == id) {
        fs::remove_file(file(root, id)).ok();
    }
}

/// Exit code and output; a command that takes too long ends with 124.
pub async fn shell(command: &str, folder: &Path, limit: Duration) -> (i32, String) {
    let child = crate::start(
        Command::new("/bin/zsh")
            .args(crate::trace::ZSH)
            .arg(command)
            .current_dir(folder)
            .env("PATH", search_path())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .kill_on_drop(true),
    );
    let child = match child {
        Ok(child) => child,
        Err(error) => return (126, error.to_string()),
    };
    let _group = child.id().map(|id| Group(id as i32));
    match tokio::time::timeout(limit, child.wait_with_output()).await {
        Ok(Ok(output)) => {
            let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&output.stderr));
            (output.status.code().unwrap_or(-1), ends(text.trim()))
        }
        Ok(Err(error)) => (126, error.to_string()),
        Err(_) => (124, String::new()),
    }
}

fn ends(text: &str) -> String {
    let count = text.chars().count();
    if count <= OUTPUT {
        return text.into();
    }
    let head: String = text.chars().take(OUTPUT / 2).collect();
    let tail: String = text.chars().skip(count - OUTPUT / 2).collect();
    format!("{head}\n[…]\n{tail}")
}

/// The next moment, in seconds since 1970, when the local clock shows `at`.
fn next_at(at: &str, now: u64) -> Option<u64> {
    let (hour, minute) = at.split_once(':')?;
    let (hour, minute) = (hour.parse::<u8>().ok()?, minute.parse::<u8>().ok()?);
    if hour > 23 || minute > 59 {
        return None;
    }
    let now = now as libc::time_t;
    // SAFETY: both calls only read and write the values they are given.
    let next = unsafe {
        let mut day: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut day);
        (day.tm_hour, day.tm_min, day.tm_sec) = (hour.into(), minute.into(), 0);
        day.tm_isdst = -1;
        let mut tomorrow = day;
        tomorrow.tm_mday += 1;
        match libc::mktime(&mut day) {
            today if today > now => today,
            _ => libc::mktime(&mut tomorrow),
        }
    };
    u64::try_from(next).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watch(command: Option<&str>, every: Option<u64>) -> Watch {
        Watch {
            id: "1".into(),
            job: "j".into(),
            agent: Provider::Claude,
            reason: "bak".into(),
            folder: std::env::temp_dir(),
            command: command.map(Into::into),
            every,
            at: None,
            repeat: false,
            due: 0,
            limit: false,
            started: false,
            found: None,
        }
    }

    #[tokio::test]
    async fn it_looks_until_the_command_succeeds() {
        let mut mail = watch(Some("echo yok; exit 1"), Some(600));
        mail.plan().unwrap();
        assert!(mail.due > now_millis() + 590_000);
        let (code, output) = mail.look().await;
        assert_eq!((code, output.as_str()), (1, "yok"));
        mail.looked(code, output);
        assert_eq!(mail.found, None);
        mail.looked(0, "yeni mail".into());
        assert_eq!(mail.found.as_deref(), Some("yeni mail"));
        assert!(!mail.goes_on());

        let mut build = watch(Some("exit 3"), None);
        build.plan().unwrap();
        assert!(build.is_background());
        build.looked(3, "hata".into());
        assert!(
            build.found.unwrap().contains('3'),
            "başarısız da olsa haber verir"
        );

        assert!(watch(None, None).plan().is_err());
        assert!(watch(Some("ls"), Some(1)).plan().is_err());
        let slow = shell("sleep 5", Path::new("/"), Duration::from_millis(50)).await;
        assert_eq!(slow.0, 124);
    }

    #[test]
    fn the_clock_comes_around_once_a_day() {
        let now = now_millis() / 1000;
        let next = next_at("09:30", now).unwrap();
        assert!(next > now && next <= now + 25 * 3600);
        assert_eq!(next_at("09:30", next - 1), Some(next));
        assert!(next_at("09:30", next).unwrap() > next + 22 * 3600);
        assert_eq!(next_at("25:00", now), None);
    }

    #[test]
    fn an_ended_watch_does_not_come_back() {
        let dir = tempfile::tempdir().unwrap();
        let mail = watch(Some("ls"), Some(60));
        mail.add(dir.path()).unwrap();
        assert_eq!(all(dir.path()), std::slice::from_ref(&mail));
        end(dir.path(), "../jobs/x");
        end(dir.path(), "1");
        mail.update(dir.path()).unwrap();
        assert!(all(dir.path()).is_empty());
    }
}
