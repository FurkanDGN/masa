//! The message board shared by the agents of a swarm.
use crate::{model::now_millis, texts::to_model};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub const USER: &str = "Kullanıcı";
pub const MASA: &str = "Masa";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Post {
    pub no: u64,
    pub at: u64,
    pub from: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<u64>,
    /// Waits for the user.
    #[serde(default)]
    pub asks: bool,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Act {
    Add,
    Take,
    Finish,
    Leave,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Entry {
    Post(Post),
    Work {
        no: u64,
        by: String,
        act: Act,
        #[serde(default)]
        what: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Work {
    pub no: u64,
    pub what: String,
    pub by: Option<String>,
    pub done: bool,
}

impl Entry {
    pub fn by(&self) -> &str {
        match self {
            Entry::Post(post) => &post.from,
            Entry::Work { by, .. } => by,
        }
    }
}

pub fn posts(entries: &[Entry]) -> impl DoubleEndedIterator<Item = &Post> {
    entries.iter().filter_map(|entry| match entry {
        Entry::Post(post) => Some(post),
        Entry::Work { .. } => None,
    })
}

pub fn works(entries: &[Entry]) -> Vec<Work> {
    let mut works: Vec<Work> = Vec::new();
    for entry in entries {
        let Entry::Work { no, by, act, what } = entry else {
            continue;
        };
        if *act == Act::Add {
            works.push(Work {
                no: *no,
                what: what.clone(),
                by: None,
                done: false,
            });
        }
        let Some(work) = works.iter_mut().find(|work| work.no == *no) else {
            continue;
        };
        match act {
            Act::Add => {}
            Act::Take => work.by = Some(by.clone()),
            Act::Finish => (work.by, work.done) = (Some(by.clone()), true),
            Act::Leave => work.by = None,
        }
    }
    works
}

/// Questions of the agents that the user has not answered yet.
pub fn open_questions(entries: &[Entry]) -> Vec<&Post> {
    let answered = |no: u64| posts(entries).any(|p| p.from == USER && p.answers == Some(no));
    let asked = posts(entries).filter(|p| p.asks && !answered(p.no));
    asked.collect()
}

#[derive(Clone, Debug)]
pub struct Board {
    file: PathBuf,
}

impl Board {
    pub fn of(root: &Path, swarm: &str) -> Self {
        Self {
            file: root.join("pano").join(format!("{swarm}.jsonl")),
        }
    }

    pub fn size(&self) -> u64 {
        fs::metadata(&self.file).map_or(0, |file| file.len())
    }

    pub fn all(&self) -> Vec<Entry> {
        let text = fs::read_to_string(&self.file).unwrap_or_default();
        entries(&text)
    }

    /// Locked, so that two agents never take the same number or the same work.
    fn add(&self, make: impl FnOnce(&[Entry]) -> Result<Entry>) -> Result<Entry> {
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut file = File::options()
            .read(true)
            .append(true)
            .create(true)
            .open(&self.file)?;
        file.lock()?;
        let mut text = String::new();
        file.read_to_string(&mut text)?;
        let entry = make(&entries(&text))?;
        file.write_all(format!("{}\n", serde_json::to_string(&entry)?).as_bytes())?;
        Ok(entry)
    }

    pub fn post(&self, post: Post) -> Result<u64> {
        let mut no = 0;
        self.add(|entries| {
            if let Some(to) = post.answers
                && !posts(entries).any(|p| p.no == to)
            {
                bail!(to_model::NO_SUCH_POST);
            }
            no = posts(entries).count() as u64 + 1;
            Ok(Entry::Post(Post {
                no,
                at: now_millis(),
                ..post
            }))
        })?;
        Ok(no)
    }

    pub fn work(&self, by: &str, act: Act, no: u64, what: &str) -> Result<u64> {
        let mut number = no;
        self.add(|entries| {
            let works = works(entries);
            if act == Act::Add {
                number = works.len() as u64 + 1;
            } else {
                let Some(work) = works.iter().find(|work| work.no == no) else {
                    bail!(to_model::NO_SUCH_WORK);
                };
                let owner = work.by.as_deref().filter(|owner| *owner != by);
                if work.done {
                    bail!(to_model::WORK_IS_DONE);
                }
                if let Some(owner) = owner {
                    bail!(to_model::work_is_taken(owner));
                }
            }
            Ok(Entry::Work {
                no: number,
                by: by.into(),
                act,
                what: what.into(),
            })
        })?;
        Ok(number)
    }

    fn place(&self, name: &str) -> PathBuf {
        self.file.with_extension(format!("{name}.okundu"))
    }

    fn read_until(&self, name: &str) -> usize {
        let text = fs::read_to_string(self.place(name)).unwrap_or_default();
        text.trim().parse().unwrap_or_default()
    }

    pub fn unread(&self, name: &str) -> Vec<Entry> {
        let new = self.all().into_iter().skip(self.read_until(name));
        new.filter(|entry| entry.by() != name).collect()
    }

    pub fn take_unread(&self, name: &str) -> Result<Vec<Entry>> {
        let all = self.all();
        let (until, count) = (self.read_until(name), all.len());
        fs::write(self.place(name), count.to_string())?;
        let new = all.into_iter().skip(until);
        Ok(new.filter(|entry| entry.by() != name).collect())
    }

    pub fn forget(&self) {
        let Some(folder) = self.file.parent() else {
            return;
        };
        let stem = self.file.file_stem().unwrap_or_default().to_string_lossy();
        let start = format!("{stem}.");
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().starts_with(&start) {
                fs::remove_file(entry.path()).ok();
            }
        }
    }
}

fn entries(text: &str) -> Vec<Entry> {
    let lines = text.lines();
    lines
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(from: &str, text: &str) -> Post {
        Post {
            from: from.into(),
            text: text.into(),
            ..Post::default()
        }
    }

    #[test]
    fn everyone_reads_the_news_of_the_others_once() {
        let dir = tempfile::tempdir().unwrap();
        let board = Board::of(dir.path(), "a");
        board
            .post(said("Claude 1", "ben testlere bakarım"))
            .unwrap();
        board.post(said("Gemini 1", "ben belgeye")).unwrap();
        let heard = board.take_unread("Claude 1").unwrap();
        assert_eq!(posts(&heard).count(), 1);
        assert!(board.unread("Claude 1").is_empty());
        assert_eq!(board.unread("Gemini 1").len(), 1);
        board.forget();
        assert!(board.all().is_empty());
        assert_eq!(fs::read_dir(dir.path().join("pano")).unwrap().count(), 0);
    }

    #[test]
    fn a_work_is_taken_by_one_agent() {
        let dir = tempfile::tempdir().unwrap();
        let board = Board::of(dir.path(), "a");
        let no = board.work("Claude 1", Act::Add, 0, "testler").unwrap();
        board.work("Claude 1", Act::Take, no, "").unwrap();
        assert!(board.work("Gemini 1", Act::Take, no, "").is_err());
        board.work("Claude 1", Act::Finish, no, "").unwrap();
        let works = works(&board.all());
        assert!(works[0].done && works[0].by.as_deref() == Some("Claude 1"));
    }

    #[test]
    fn numbers_stay_apart_when_many_write_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let board = Board::of(dir.path(), "a");
        std::thread::scope(|scope| {
            for name in ["a", "b", "c", "d"] {
                let board = board.clone();
                scope.spawn(move || {
                    for _ in 0..10 {
                        board.post(said(name, "merhaba")).unwrap();
                    }
                });
            }
        });
        let all = board.all();
        let numbers: Vec<_> = posts(&all).map(|p| p.no).collect();
        assert_eq!(numbers, (1..=40).collect::<Vec<_>>());
    }

    #[test]
    fn a_question_stays_open_until_the_user_answers() {
        let dir = tempfile::tempdir().unwrap();
        let board = Board::of(dir.path(), "a");
        let asks = Post {
            asks: true,
            ..said("Claude 1", "Hangisi?")
        };
        let no = board.post(asks).unwrap();
        assert_eq!(open_questions(&board.all()).len(), 1);
        let answer = Post {
            answers: Some(no),
            ..said(USER, "İlki")
        };
        board.post(answer).unwrap();
        assert!(open_questions(&board.all()).is_empty());
    }
}
