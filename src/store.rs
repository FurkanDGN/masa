use crate::texts::to_user;
use crate::{
    attach,
    model::{AnswerStatus, Job, Provider},
    shelf::Shelf,
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File, TryLockError},
    path::{Path, PathBuf},
    time::Duration,
};

/// How long the whole of a long output is kept.
const KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub vault: Option<PathBuf>,
    /// The user removed the vault, so it is not picked again automatically.
    pub vault_off: bool,
    pub models: BTreeMap<Provider, String>,
    /// Who answers; the first one does the work.
    pub targets: Vec<Provider>,
    /// Whether the others check the first one's answer instead of answering by themselves.
    pub others_check: bool,
    /// Folder of the last job; new jobs start there.
    pub folder: Option<PathBuf>,
    /// Whether agents wait for a yes before they reach outside their folder.
    pub ask_first: bool,
    /// Whether Claude stops waiting for a command after a while, and after how many seconds.
    pub to_background: bool,
    pub background_after: u32,
    /// Whether work cut short by a limit goes on by itself once the limit starts over.
    pub go_on_at_reset: bool,
    /// How long the pointer rests at a side before its list opens, in milliseconds.
    pub side_after: u64,
    /// Whether commands that read a whole disk are stopped; so many folders deep they may go.
    pub stop_disk_scans: bool,
    pub scan_depth: u32,
    /// The same for queries that read a whole table, and how many rows they may ask for.
    pub stop_table_scans: bool,
    pub scan_rows: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            vault: None,
            vault_off: false,
            models: BTreeMap::new(),
            targets: vec![Provider::Claude],
            others_check: true,
            folder: None,
            ask_first: false,
            to_background: true,
            background_after: 15,
            go_on_at_reset: true,
            side_after: 100,
            stop_disk_scans: true,
            scan_depth: 3,
            stop_table_scans: true,
            scan_rows: 1000,
        }
    }
}

impl Settings {
    /// As they are saved right now, for the programs that agents start.
    pub fn at(root: &Path) -> Self {
        let text = fs::read(root.join("settings.json")).ok();
        let saved = text.and_then(|text| serde_json::from_slice(&text).ok());
        saved.unwrap_or_default()
    }

    /// Empty means the agent's own default.
    pub fn model(&self, provider: Provider) -> String {
        self.models.get(&provider).cloned().unwrap_or_default()
    }

    pub fn patience(&self) -> Option<u32> {
        self.to_background.then_some(self.background_after.max(1))
    }
}

#[derive(Clone, Debug)]
pub struct Store {
    root: PathBuf,
}

/// How the user wants to be spoken to, in their own words.
pub fn manners(root: &Path) -> Option<String> {
    own_words(&root.join("konusma.md"))
}

/// What the user wants to hold in every job.
pub fn rules(root: &Path) -> Option<String> {
    own_words(&root.join("kurallar.md"))
}

fn own_words(file: &Path) -> Option<String> {
    let text = fs::read_to_string(file).ok()?;
    Some(text.trim().to_string()).filter(|text| !text.is_empty())
}

impl Store {
    pub fn open(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(root.join("jobs")).with_context(|| to_user::not_opened(&root))?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Only one Masa works on a folder at a time. None when another one already does; the folder
    /// is free again once the file is dropped.
    pub fn claim(&self) -> Result<Option<File>> {
        let path = self.root.join("masa.lock");
        let file = File::options().create(true).append(true).open(&path);
        let file = file.with_context(|| to_user::not_opened(&path))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error.into()),
        }
    }

    /// Clears away the long outputs nobody has needed for a while.
    pub fn tidy(&self) {
        // No agent outlives Masa, so nobody waits for these any more.
        fs::remove_dir_all(crate::behind::folder(&self.root)).ok();
        let outputs = fs::read_dir(self.root.join("ciktilar"));
        for output in outputs.into_iter().flatten().flatten() {
            let written = output.metadata().and_then(|data| data.modified());
            let age = written.ok().and_then(|at| at.elapsed().ok());
            if age.is_some_and(|age| age > KEPT) {
                fs::remove_file(output.path()).ok();
            }
        }
    }

    pub fn default_root() -> Result<PathBuf> {
        if let Some(root) = std::env::var_os("MASA_HOME") {
            return Ok(root.into());
        }
        Ok(dirs::data_dir()
            .context(to_user::NO_DATA_FOLDER)?
            .join("masa"))
    }

    pub fn settings(&self) -> Result<Settings> {
        let path = self.root.join("settings.json");
        if !path.exists() {
            return Ok(Settings::default());
        }
        read_json(&path)
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        let path = self.root.join("settings.json");
        keep_broken::<Settings>(&path)?;
        write_json(&path, settings)
    }

    pub fn shelf(&self) -> Result<Shelf> {
        let path = self.root.join("duzen.json");
        if !path.exists() {
            return Ok(Shelf::default());
        }
        read_json(&path).map(Shelf::repaired)
    }

    pub fn save_shelf(&self, shelf: &Shelf) -> Result<()> {
        let path = self.root.join("duzen.json");
        keep_broken::<Shelf>(&path)?;
        write_json(&path, shelf)
    }

    /// Jobs by when the user looked at them, the latest first.
    pub fn looked(&self) -> Vec<String> {
        read_json(&self.root.join("bakilanlar.json")).unwrap_or_default()
    }

    pub fn save_looked(&self, looked: &[String]) -> Result<()> {
        write_json(&self.root.join("bakilanlar.json"), &looked)
    }

    /// Returns readable jobs, newest first, and the files that could not be read.
    pub fn jobs(&self) -> Result<(Vec<Job>, Vec<PathBuf>)> {
        let (mut jobs, mut unreadable) = (Vec::new(), Vec::new());
        for entry in fs::read_dir(self.root.join("jobs"))? {
            let path = entry?.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            match read_json::<Job>(&path) {
                Ok(mut job) => {
                    for answer in job.turns.iter_mut().flat_map(|t| &mut t.answers) {
                        if answer.status == AnswerStatus::Running {
                            answer.status = AnswerStatus::Stopped;
                        }
                    }
                    if !job.queue.is_empty() {
                        let unsent = job.queue.drain(..).chain([job.draft.clone()]);
                        let unsent: Vec<_> = unsent.filter(|text| !text.is_empty()).collect();
                        job.draft = attach::merge(&unsent);
                    }
                    jobs.push(job);
                }
                Err(_) => unreadable.push(path),
            }
        }
        let known: HashSet<String> = jobs.iter().map(|j| j.id.clone()).collect();
        let index = self.root.join("arsiv.json");
        if index.exists() {
            match read_json::<Vec<Job>>(&index) {
                Ok(old) => jobs.extend(
                    old.into_iter()
                        .filter(|j| !known.contains(&j.id) && self.archive(&j.id).exists()),
                ),
                Err(_) => unreadable.push(index),
            }
        }
        for job in jobs.extract_if(.., |j| j.days_left() == Some(0)) {
            // What cannot be removed now is tried again next time.
            if self.remove_job(&job.id).is_ok() {
                attach::forget(&self.root, &job.files(0));
            }
        }
        jobs.sort_by_key(|j| std::cmp::Reverse(j.updated_at));
        Ok((jobs, unreadable))
    }

    fn archive(&self, id: &str) -> PathBuf {
        self.root.join("arsiv").join(format!("{id}.json"))
    }

    /// Whether the job is on disk, even if its file cannot be read.
    pub fn has_job(&self, id: &str) -> bool {
        self.job_file(id).exists() || self.archive(id).exists()
    }

    fn job_file(&self, id: &str) -> PathBuf {
        self.root.join("jobs").join(format!("{id}.json"))
    }

    /// The whole of a job whose title came from the archive.
    pub fn archived_job(&self, id: &str) -> Result<Job> {
        let mut job: Job = read_json(&self.archive(id))?;
        job.archived = false;
        Ok(job)
    }

    pub fn save_job(&self, job: &Job) -> Result<()> {
        write_json(&self.job_file(&job.id), job)
    }

    fn remove_job(&self, id: &str) -> Result<()> {
        for path in [self.job_file(id), self.archive(id)] {
            if path.exists() {
                fs::remove_file(&path).with_context(|| to_user::not_deleted(&path))?;
            }
        }
        // An id that is not one plain name would reach other folders.
        if Path::new(id).file_name() == Some(id.as_ref()) {
            fs::remove_dir_all(self.root.join("gemini").join(id)).ok();
        }
        Ok(())
    }
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let bytes = fs::read(path).with_context(|| to_user::not_read(path))?;
    serde_json::from_slice(&bytes).with_context(|| to_user::broken(path))
}

/// Moves a file that cannot be read out of the way, so that writing never destroys it.
fn keep_broken<T: DeserializeOwned>(path: &Path) -> Result<()> {
    if !path.exists() || read_json::<T>(path).is_ok() {
        return Ok(());
    }
    let aside = path.with_extension(format!("bozuk-{}.json", crate::model::now_millis()));
    fs::rename(path, &aside).with_context(|| to_user::not_written(&aside))
}

pub(crate) fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let temp = path.with_extension("tmp");
    fs::write(&temp, serde_json::to_vec_pretty(value)?)
        .with_context(|| to_user::not_written(&temp))?;
    fs::rename(&temp, path).with_context(|| to_user::not_written(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Answer, Turn};

    #[test]
    fn jobs_survive_a_restart_and_running_answers_become_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap();
        let mut job = Job::new("merhaba");
        job.turns.push(Turn {
            prompt: "merhaba".into(),
            label: None,
            notes: vec![],
            answers: vec![Answer::running(Provider::Claude, "m".into())],
        });
        store.save_job(&job).unwrap();
        fs::write(dir.path().join("jobs/bozuk.json"), "{").unwrap();

        let (jobs, unreadable) = store.jobs().unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].turns[0].answers[0].status, AnswerStatus::Stopped);
        assert_eq!(unreadable.len(), 1);
    }

    #[test]
    fn a_broken_file_is_kept_when_a_new_one_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap();
        let kept = |start: &str| {
            let files = fs::read_dir(dir.path()).unwrap();
            let names = files.map(|f| f.unwrap().file_name().into_string().unwrap());
            let mut names = names.filter(|name| name.starts_with(start));
            names
                .next()
                .map(|name| fs::read_to_string(dir.path().join(name)).unwrap())
        };
        store.save_shelf(&Shelf::default()).unwrap();
        store.save_shelf(&Shelf::default()).unwrap();
        assert_eq!(kept("duzen.bozuk-"), None);
        fs::write(dir.path().join("duzen.json"), "{\"areas\": [").unwrap();
        assert!(store.shelf().is_err());
        store.save_shelf(&Shelf::default()).unwrap();
        assert!(store.shelf().is_ok());
        assert_eq!(kept("duzen.bozuk-").unwrap(), "{\"areas\": [");
        fs::write(dir.path().join("settings.json"), "{").unwrap();
        store.save_settings(&Settings::default()).unwrap();
        assert_eq!(kept("settings.bozuk-").unwrap(), "{");
    }

    #[test]
    fn one_masa_at_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap();
        let first = store.claim().unwrap();
        assert!(first.is_some());
        assert!(store.claim().unwrap().is_none());
        drop(first);
        // A process another test is starting holds a copy of the lock for a moment.
        let free = (0..50).any(|_| {
            std::thread::sleep(Duration::from_millis(20));
            store.claim().unwrap().is_some()
        });
        assert!(free);
    }

    #[test]
    fn only_old_outputs_are_cleared_away() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap();
        let folder = dir.path().join("ciktilar");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("yeni.txt"), "").unwrap();
        let old = File::create(folder.join("eski.txt")).unwrap();
        let long_ago = std::time::SystemTime::now() - KEPT - Duration::from_secs(60);
        old.set_modified(long_ago).unwrap();
        store.tidy();
        assert!(folder.join("yeni.txt").exists() && !folder.join("eski.txt").exists());
    }

    #[test]
    fn settings_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap();
        let mut settings = store.settings().unwrap();
        assert_eq!(settings.model(Provider::Gemini), "");
        settings
            .models
            .insert(Provider::Gemini, "gemini-4-neon".into());
        store.save_settings(&settings).unwrap();
        assert_eq!(
            store.settings().unwrap().model(Provider::Gemini),
            "gemini-4-neon"
        );
    }

    #[test]
    fn trash_is_emptied_after_thirty_days_and_archive_opens_on_demand() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap();
        let day = 24 * 60 * 60 * 1000;
        let job = |id: &str, days: Option<u64>| Job {
            id: id.into(),
            trashed_at: days.map(|d| crate::model::now_millis() - d * day),
            ..Job::new(id)
        };
        store.save_job(&job("yeni-cop", Some(29))).unwrap();
        store.save_job(&job("eski-cop", Some(30))).unwrap();
        for id in ["yeni-cop", "eski-cop"] {
            fs::create_dir_all(dir.path().join("gemini").join(id)).unwrap();
        }
        fs::create_dir(dir.path().join("arsiv")).unwrap();
        let old = Job {
            archived: true,
            ..job("arsivli", None)
        };
        let gone = Job {
            archived: true,
            ..job("dosyasiz", None)
        };
        write_json(&dir.path().join("arsiv/arsivli.json"), &old).unwrap();
        write_json(&dir.path().join("arsiv.json"), &vec![old, gone]).unwrap();

        let (jobs, _) = store.jobs().unwrap();
        let mut ids: Vec<_> = jobs.iter().map(|j| j.id.as_str()).collect();
        ids.sort();
        assert_eq!(ids, ["arsivli", "yeni-cop"]);
        assert!(!store.has_job("eski-cop") && store.has_job("yeni-cop"));
        assert!(!dir.path().join("gemini/eski-cop").exists());
        assert!(dir.path().join("gemini/yeni-cop").exists());
        assert!(!store.archived_job("arsivli").unwrap().archived);
    }
}
