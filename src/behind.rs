//! Commands of the door that go on in the background: how the door learns that Claude should not
//! wait any longer, and how their results come back to Claude.
use crate::texts::to_model;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Serialize, Deserialize)]
pub struct Outcome {
    pub text: String,
    pub failed: bool,
}

pub fn folder(root: &Path) -> PathBuf {
    root.join("arkada")
}

fn way(root: &Path, job: &str) -> PathBuf {
    folder(root).join(format!("{job}.yol"))
}

/// The user has said something; whatever the door runs for this job goes to the background.
pub fn make_way(root: &Path, job: &str) -> Result<()> {
    fs::create_dir_all(folder(root))?;
    Ok(fs::write(way(root, job), "")?)
}

pub fn is_way_wanted(root: &Path, job: &str, since: SystemTime) -> bool {
    let wanted = fs::metadata(way(root, job)).and_then(|file| file.modified());
    wanted.is_ok_and(|at| at >= since)
}

pub fn put(root: &Path, id: u64, outcome: &Outcome) -> Result<()> {
    fs::create_dir_all(folder(root))?;
    let file = folder(root).join(format!("{id}.json"));
    let temp = file.with_extension("tmp");
    fs::write(&temp, serde_json::to_vec(outcome)?)?;
    Ok(fs::rename(temp, file)?)
}

/// The result of a command, once; none while it still runs.
pub fn take(root: &Path, id: u64) -> Option<Outcome> {
    let file = folder(root).join(format!("{id}.json"));
    let bytes = fs::read(&file).ok()?;
    fs::remove_file(file).ok();
    Some(serde_json::from_slice(&bytes).unwrap_or(Outcome {
        text: String::new(),
        failed: true,
    }))
}

/// The number in what the door answered when it moved a command to the background.
pub fn moved(answer: &str) -> Option<u64> {
    let rest = answer.strip_prefix(to_model::MOVED_MARK)?;
    rest.split_once(']')?.0.parse().ok()
}
