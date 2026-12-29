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
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub vault: Option<PathBuf>,
    /// The user removed the vault, so it is not picked again automatically.
    pub vault_off: bool,
    pub models: BTreeMap<Provider, String>,
    pub targets: Vec<Provider>,
    /// Folder of the last job; new jobs start there.
    pub folder: Option<PathBuf>,
    /// Whether agents wait for a yes before they reach outside their folder.
    pub ask_first: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            vault: None,
            vault_off: false,
            models: BTreeMap::new(),
            targets: vec![Provider::Claude],
            folder: None,
            ask_first: false,
        }
    }
}

impl Settings {
    /// Empty means the agent's own default.
    pub fn model(&self, provider: Provider) -> String {
        self.models.get(&provider).cloned().unwrap_or_default()
    }
}

#[derive(Clone, Debug)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn open(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(root.join("jobs")).with_context(|| to_user::not_opened(&root))?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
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
        write_json(&self.root.join("settings.json"), settings)
    }

    pub fn shelf(&self) -> Result<Shelf> {
        let path = self.root.join("duzen.json");
        if !path.exists() {
            return Ok(Shelf::default());
        }
        read_json(&path).map(Shelf::repaired)
    }

    pub fn save_shelf(&self, shelf: &Shelf) -> Result<()> {
        write_json(&self.root.join("duzen.json"), shelf)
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
            self.remove_job(&job.id)?;
            attach::forget(&self.root, &job.files(0));
        }
        jobs.sort_by_key(|j| std::cmp::Reverse(j.updated_at));
        Ok((jobs, unreadable))
    }

    fn archive(&self, id: &str) -> PathBuf {
        self.root.join("arsiv").join(format!("{id}.json"))
    }

    /// The whole of a job whose title came from the archive.
    pub fn archived_job(&self, id: &str) -> Result<Job> {
        let mut job: Job = read_json(&self.archive(id))?;
        job.archived = false;
        Ok(job)
    }

    pub fn save_job(&self, job: &Job) -> Result<()> {
        write_json(
            &self.root.join("jobs").join(format!("{}.json", job.id)),
            job,
        )
    }

    fn remove_job(&self, id: &str) -> Result<()> {
        for path in [
            self.root.join("jobs").join(format!("{id}.json")),
            self.archive(id),
        ] {
            if path.exists() {
                fs::remove_file(&path).with_context(|| to_user::not_deleted(&path))?;
            }
        }
        Ok(())
    }
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let bytes = fs::read(path).with_context(|| to_user::not_read(path))?;
    serde_json::from_slice(&bytes).with_context(|| to_user::broken(path))
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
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
        assert!(!dir.path().join("jobs/eski-cop.json").exists());
        assert!(!store.archived_job("arsivli").unwrap().archived);
    }
}
