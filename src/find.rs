use crate::catalog::fold;
use serde::Deserialize;
use std::{
    collections::HashMap,
    ops::Range,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

const READERS: usize = 6;
/// Letters shown around the word that was found.
const BEFORE: usize = 24;
const AFTER: usize = 90;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub turn: usize,
    pub text: String,
    pub at: Range<usize>,
}

#[derive(Deserialize)]
struct Chat {
    turns: Vec<Turn>,
}

#[derive(Deserialize)]
struct Turn {
    prompt: String,
    answers: Vec<Answer>,
}

#[derive(Deserialize)]
struct Answer {
    text: String,
}

pub struct Query(Vec<String>);

impl Query {
    pub fn new(text: &str) -> Self {
        Self(fold(text).split_whitespace().map(String::from).collect())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn is_in(&self, text: &str) -> bool {
        let text = fold(text);
        self.0.iter().all(|word| text.contains(word))
    }

    fn piece_of(&self, text: &str) -> Option<(String, Range<usize>)> {
        let word = self.0.first()?;
        let line = text.lines().find(|line| fold(line).contains(word))?;
        let starts: Vec<usize> = line.char_indices().map(|(at, _)| at).collect();
        let mut folded = String::new();
        let mut ends = Vec::with_capacity(starts.len());
        for letter in line.chars() {
            folded.push_str(&fold(letter.encode_utf8(&mut [0; 4])));
            ends.push(folded.len());
        }
        let at = folded.find(word)?;
        let first = ends.iter().position(|end| *end > at)?;
        let last = ends.iter().position(|end| *end >= at + word.len())?;
        let from = first.saturating_sub(BEFORE);
        let to = (last + AFTER).min(starts.len());
        let byte = |ix: usize| starts.get(ix).copied().unwrap_or(line.len());
        let mut piece = String::from(if from > 0 { "…" } else { "" });
        let shift = piece.len();
        piece.push_str(&line[byte(from)..byte(to)]);
        let place = |ix: usize| byte(ix) - byte(from) + shift;
        Some((piece, place(first)..place(last + 1)))
    }

    fn find_in(&self, chat: &[u8]) -> Option<Found> {
        let chat: Chat = serde_json::from_slice(chat).ok()?;
        chat.turns.iter().enumerate().rev().find_map(|(ix, turn)| {
            let mut text = turn.prompt.clone();
            for answer in &turn.answers {
                text.push('\n');
                text.push_str(&answer.text);
            }
            let (text, at) = self.is_in(&text).then(|| self.piece_of(&text))??;
            Some(Found { turn: ix, text, at })
        })
    }
}

/// Chat id and the last turn that has every word of the query.
pub fn in_messages(root: &Path, query: &Query, stop: &AtomicBool) -> HashMap<String, Found> {
    let files: Vec<PathBuf> = ["arsiv", "jobs"]
        .iter()
        .filter_map(|folder| std::fs::read_dir(root.join(folder)).ok())
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|kind| kind == "json"))
        .collect();
    let next = AtomicUsize::new(0);
    let read = || {
        let mut found = Vec::new();
        while let Some(path) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let chat = std::fs::read(path).ok();
            let turn = chat.and_then(|chat| query.find_in(&chat));
            let id = path.file_stem().and_then(|id| id.to_str());
            found.extend(id.map(String::from).zip(turn));
        }
        found
    };
    std::thread::scope(|scope| {
        let readers: Vec<_> = (0..READERS).map(|_| scope.spawn(read)).collect();
        let found = readers.into_iter().filter_map(|reader| reader.join().ok());
        found.flatten().collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Answer, Job, Provider, Turn};

    #[test]
    fn words_are_found_in_questions_and_answers_of_old_and_new_chats() {
        let dir = tempfile::tempdir().unwrap();
        let turn = |prompt: &str, text: &str| Turn {
            prompt: prompt.into(),
            label: None,
            notes: vec![],
            answers: vec![Answer {
                text: text.into(),
                ..Answer::running(Provider::Claude, Default::default())
            }],
        };
        for (folder, prompt, text) in [
            ("arsiv", "Kahve makinesi", "Su ISITICISI bozuk."),
            ("jobs", "Isıtıcı nerede?", "Rafta."),
        ] {
            let mut job = Job::new("başlık");
            job.turns = vec![turn(prompt, text), turn("sonra", "tamam")];
            std::fs::create_dir(dir.path().join(folder)).unwrap();
            let file = dir.path().join(folder).join(format!("{folder}.json"));
            std::fs::write(file, serde_json::to_vec(&job).unwrap()).unwrap();
        }
        let find = |text: &str| {
            let found = in_messages(dir.path(), &Query::new(text), &AtomicBool::new(false));
            let found = found.into_iter().map(|(id, found)| (id, found.turn));
            let mut found: Vec<_> = found.collect();
            found.sort();
            found
        };
        assert_eq!(
            find("ısıtıcı"),
            [("arsiv".to_string(), 0), ("jobs".to_string(), 0)]
        );
        assert_eq!(find("bozuk kahve"), [("arsiv".to_string(), 0)]);
        assert!(find("çay").is_empty());
        let long = format!("{} İçinde IŞIK var", "uzun ".repeat(20));
        let (piece, at) = Query::new("ışık").piece_of(&long).unwrap();
        assert!(piece.starts_with('…'));
        assert_eq!(&piece[at], "IŞIK");
        let stopped = in_messages(dir.path(), &Query::new("su"), &AtomicBool::new(true));
        assert!(stopped.is_empty());
    }
}
