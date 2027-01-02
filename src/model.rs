use crate::attach;
use crate::figure::Asked;
use crate::shown::{self, Lines};
use crate::texts::to_model;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::OnceLock,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Claude,
    Chatgpt,
    Gemini,
}

impl Provider {
    pub const ALL: [Provider; 3] = [Provider::Claude, Provider::Chatgpt, Provider::Gemini];

    pub fn name(self) -> &'static str {
        match self {
            Provider::Claude => "Claude",
            Provider::Chatgpt => "ChatGPT",
            Provider::Gemini => "Gemini",
        }
    }

    pub fn program(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::Chatgpt => "codex",
            Provider::Gemini => "agy",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnswerStatus {
    Running,
    Done,
    Failed,
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    pub file: PathBuf,
    pub ratio: f32,
    #[serde(default)]
    pub caption: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drawing {
    pub title: String,
    pub pictures: Vec<Picture>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Read,
    Write,
    Run,
    Web,
    Page,
    Find,
    Open,
    Use,
    Board,
    Think,
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub at: usize,
    #[serde(default)]
    pub tool: Option<Tool>,
    pub what: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub output: String,
    #[serde(default)]
    pub failed: bool,
    #[serde(default)]
    pub behind: bool,
    #[serde(skip)]
    pub id: String,
    #[serde(skip)]
    pub running: bool,
    #[serde(skip)]
    pub lines: OnceLock<Option<Lines>>,
}

impl Step {
    pub fn lines(&self) -> Option<Lines> {
        let count = || (self.tool == Some(Tool::Write)).then(|| shown::lines(&self.detail));
        *self.lines.get_or_init(|| count().flatten())
    }

    pub fn said(at: usize, text: String) -> Self {
        Self {
            at,
            tool: None,
            what: text,
            detail: String::new(),
            output: String::new(),
            failed: false,
            behind: false,
            id: String::new(),
            running: false,
            lines: OnceLock::new(),
        }
    }

    pub fn is_command(&self) -> bool {
        match self.tool {
            Some(Tool::Run) => true,
            Some(Tool::Other) => !self.detail.split_once('\n').is_some_and(|(name, input)| {
                name.contains('/')
                    && !name.contains(' ')
                    && (input == "null" || input.starts_with('{'))
            }),
            _ => false,
        }
    }
}

/// What an agent is started with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Engine {
    pub model: String,
    pub effort: String,
    pub fast: Option<String>,
}

/// The agents a chat is written to, and their models.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picks {
    pub models: BTreeMap<Provider, String>,
    pub efforts: BTreeMap<Provider, String>,
    pub fast: bool,
    pub targets: Vec<Provider>,
    pub others_check: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    Alone,
    Checked,
    Apart,
}

impl Way {
    pub const ALL: [Self; 3] = [Self::Alone, Self::Checked, Self::Apart];
}

impl Default for Picks {
    fn default() -> Self {
        Self {
            models: BTreeMap::new(),
            efforts: BTreeMap::new(),
            fast: false,
            targets: vec![Provider::Claude],
            others_check: true,
        }
    }
}

impl Picks {
    pub fn way(&self) -> Way {
        match (self.targets.len() > 1, self.others_check) {
            (false, _) => Way::Alone,
            (true, true) => Way::Checked,
            (true, false) => Way::Apart,
        }
    }

    pub fn model(&self, provider: Provider) -> String {
        let chosen = self.models.get(&provider).cloned();
        // Left to itself, Claude Code may start an older model than it recommends.
        chosen.unwrap_or_else(|| match provider {
            Provider::Claude => "opus".into(),
            _ => String::new(),
        })
    }

    pub fn effort(&self, provider: Provider) -> String {
        self.efforts.get(&provider).cloned().unwrap_or_default()
    }

    /// What a chat goes on with that was started before chats kept their own picks.
    pub fn of(job: &Job, usual: &Self) -> Self {
        let mut picks = usual.clone();
        for answer in job.turns.iter().flat_map(|turn| &turn.answers) {
            let of = answer.provider;
            // "opus" stays, so that the chat also gets the next Opus.
            if !answer.model.contains(&usual.model(of)) {
                picks.models.insert(of, answer.model.clone());
            }
            if !answer.effort.is_empty() {
                picks.efforts.insert(of, answer.effort.clone());
            }
        }
        let last = job.turns.last().map(|turn| &turn.answers);
        if let Some(answers) = last.filter(|answers| !answers.is_empty()) {
            picks.targets = answers.iter().map(|answer| answer.provider).collect();
            picks.fast = answers.iter().any(|answer| answer.fast.is_some());
            if answers.len() > 1 {
                picks.others_check = answers.iter().any(|answer| answer.checks);
            }
        }
        picks
    }

    /// Takes over what was never chosen here, so that it cannot change from outside.
    pub fn filled(mut self, usual: &Self) -> Self {
        for provider in Provider::ALL {
            if !self.models.contains_key(&provider) && !usual.model(provider).is_empty() {
                self.models.insert(provider, usual.model(provider));
            }
            if !self.efforts.contains_key(&provider) && !usual.effort(provider).is_empty() {
                self.efforts.insert(provider, usual.effort(provider));
            }
        }
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub provider: Provider,
    pub model: String,
    #[serde(default)]
    pub effort: String,
    #[serde(default)]
    pub fast: Option<String>,
    pub text: String,
    pub status: AnswerStatus,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub saved: bool,
    #[serde(default)]
    pub reads: bool,
    #[serde(default)]
    pub checks: bool,
    #[serde(default)]
    pub drawings: Vec<Drawing>,
    #[serde(default)]
    pub stopped_by: Option<String>,
    #[serde(default)]
    pub steps: Vec<Step>,
    /// It was running when the app was closed.
    #[serde(skip)]
    pub cut: bool,
}

impl Answer {
    pub fn running(provider: Provider, engine: Engine) -> Self {
        Self {
            provider,
            model: engine.model,
            effort: engine.effort,
            fast: engine.fast,
            text: String::new(),
            status: AnswerStatus::Running,
            error: None,
            saved: false,
            reads: false,
            checks: false,
            drawings: Vec::new(),
            stopped_by: None,
            steps: Vec::new(),
            cut: false,
        }
    }

    pub fn words(&self) -> String {
        crate::figure::plain_text(&self.text)
    }

    /// What it asks after its last step, as the questions before that are answered.
    pub fn asked(&self) -> Vec<Asked> {
        crate::figure::asked(self.last_words())
    }

    /// What it wrote after its last step.
    pub fn last_words(&self) -> &str {
        let steps = self.steps.iter().filter(|s| s.tool != Some(Tool::Think));
        let from = steps.map(|step| step.at).max().unwrap_or(0);
        &self.text[self.text.floor_char_boundary(from)..]
    }

    pub fn think(&mut self, more: &str) {
        let at = self.text.len();
        let last = self.steps.last_mut().filter(|s| s.at == at && s.running);
        match last.filter(|s| s.tool == Some(Tool::Think)) {
            Some(step) => step.detail.push_str(more),
            None => self.steps.push(Step {
                tool: Some(Tool::Think),
                detail: more.trim_start().into(),
                running: true,
                ..Step::said(at, String::new())
            }),
        }
    }

    pub fn end_thought(&mut self) {
        let last = self.steps.last_mut();
        if let Some(step) = last.filter(|s| s.running && s.tool == Some(Tool::Think)) {
            step.detail.truncate(step.detail.trim_end().len());
            step.running = false;
        }
    }

    /// Adds a step, or completes the one that was shown while its call was being written.
    pub fn take_step(&mut self, step: Step) {
        let mut steps = self.steps.iter_mut().rev();
        match steps.find(|s| s.running && !s.id.is_empty() && s.id == step.id) {
            Some(known) => {
                let (at, output) = (known.at, std::mem::take(&mut known.output));
                *known = Step { at, output, ..step };
            }
            None => self.steps.push(step),
        }
    }

    pub fn story(&self) -> String {
        let mut story = String::new();
        let mut from = 0;
        for step in self.steps.iter().filter(|s| s.tool.is_none()) {
            let to = self.text.floor_char_boundary(step.at).max(from);
            story.push_str(&self.text[from..to]);
            story.push_str(&to_model::said_meanwhile(&step.what));
            from = to;
        }
        story + &self.text[from..]
    }

    pub fn works_behind(&self) -> bool {
        self.steps.iter().any(|s| s.behind && s.running)
    }

    pub fn told(&self) -> String {
        let done = |s: &&Step| s.tool.is_some_and(|tool| tool != Tool::Think);
        let done: Vec<_> = self.steps.iter().filter(done).collect();
        let skipped = done.len().saturating_sub(STEPS_TOLD);
        let lines = done[skipped..].iter().map(|step| {
            let whole = match step.detail.is_empty() {
                true => &step.what,
                false => &step.detail,
            };
            let line: String = whole.split_whitespace().collect::<Vec<_>>().join(" ");
            let line: String = line.chars().take(STEP_TOLD).collect();
            to_model::step_told(&line, step.failed)
        });
        let lines: Vec<_> = lines.collect();
        let mut text = self.story().trim().to_string();
        if !lines.is_empty() {
            text.push_str(&to_model::steps_told(&lines.join("\n"), skipped));
        }
        match self.status {
            AnswerStatus::Failed => text.push_str(&to_model::broke_off(
                self.error.as_deref().unwrap_or_default(),
            )),
            AnswerStatus::Stopped => text.push_str(&format!("\n{}", self.cut_short())),
            _ => {}
        }
        text
    }

    pub fn cut_short(&self) -> &'static str {
        match (self.status, &self.stopped_by) {
            (AnswerStatus::Stopped, Some(_)) => to_model::USER_STOPPED,
            (AnswerStatus::Stopped, None) => to_model::CUT_BY_CLOSING,
            _ => "",
        }
    }

    fn has_happened(&self) -> bool {
        let empty = self.text.trim().is_empty() && self.steps.is_empty();
        self.status != AnswerStatus::Running && !empty
    }

    pub fn has_not_begun(&self) -> bool {
        let empty = self.text.is_empty() && self.steps.iter().all(|step| step.tool.is_none());
        self.checks && empty && self.status == AnswerStatus::Stopped && self.stopped_by.is_none()
    }

    pub fn is_shareable(&self) -> bool {
        matches!(self.status, AnswerStatus::Done | AnswerStatus::Stopped)
            && !self.text.trim().is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub source: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    pub prompt: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub notes: Vec<Note>,
    pub answers: Vec<Answer>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub turns: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub named: bool,
    pub updated_at: u64,
    #[serde(default)]
    pub unread: bool,
    #[serde(default)]
    pub draft: String,
    #[serde(default)]
    pub queue: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub untold: Vec<String>,
    #[serde(default)]
    pub turns: Vec<Turn>,
    #[serde(default)]
    pub sessions: BTreeMap<Provider, Session>,
    #[serde(default)]
    pub folder: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picks: Option<Picks>,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub trashed_at: Option<u64>,
    /// The chat this agent works for; such chats are not listed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub under: Option<Under>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swarm: Option<Swarm>,
    #[serde(skip)]
    pub asking: bool,
    /// Agents of the swarm are at work.
    #[serde(skip)]
    pub busy: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Under {
    pub job: String,
    pub turn: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Swarm {
    pub goal: String,
    pub minutes: u64,
    pub ends_at: u64,
    /// The chat it was started from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Under>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Waiting {
    Asking,
    Failed,
    Finished,
}

pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}

const DAY: u64 = 24 * 60 * 60 * 1000;
const TRASH_DAYS: u64 = 30;

const HISTORY: usize = 40_000;
const STEPS_TOLD: usize = 20;
const STEP_TOLD: usize = 160;

const TITLE: usize = 48;

fn first_line(prompt: &str) -> String {
    let (text, files) = attach::split(prompt);
    let line = text.trim().lines().next().unwrap_or_default().trim();
    let file = files.first().filter(|_| line.is_empty());
    let file = file.map(|file| attach::name(file)).unwrap_or_default();
    if line.is_empty() { file } else { line.into() }
}

pub fn title_from(prompt: &str) -> String {
    let line = first_line(prompt);
    let mut title: String = line.chars().take(TITLE).collect();
    if line.chars().count() > TITLE {
        title.push('…');
    }
    title
}

impl Turn {
    pub fn heading(&self) -> &str {
        match &self.label {
            Some(label) => label,
            None => {
                let text = attach::split(&self.prompt).0;
                text.split_once(to_model::CONTEXT).map_or(text, |p| p.1)
            }
        }
    }
}

impl Job {
    pub fn new(prompt: &str) -> Self {
        let now = now_millis();
        Self {
            id: format!("{:x}-{:x}", crate::door::stamp(), std::process::id()),
            title: title_from(prompt),
            named: false,
            updated_at: now,
            unread: false,
            draft: String::new(),
            queue: Vec::new(),
            untold: Vec::new(),
            turns: Vec::new(),
            sessions: BTreeMap::new(),
            folder: None,
            picks: None,
            archived: false,
            trashed_at: None,
            under: None,
            swarm: None,
            asking: false,
            busy: false,
        }
    }

    pub fn whole_title(&self) -> String {
        let line = self.turns.first().map(|turn| first_line(&turn.prompt));
        let line = line.unwrap_or_else(|| first_line(&self.draft));
        match title_from(&line) == self.title {
            true => line,
            false => self.title.clone(),
        }
    }

    pub fn is_parked(&self) -> bool {
        self.turns.is_empty() && !self.archived && self.swarm.is_none()
    }

    pub fn was_cut(&self) -> bool {
        !self.cut_agents().is_empty()
    }

    /// The agents of the last turn that were at work when the app was closed.
    pub fn cut_agents(&self) -> Vec<Provider> {
        let answers = self.turns.last().into_iter().flat_map(|t| &t.answers);
        let cut: Vec<_> = answers.filter(|a| a.cut).collect();
        // An agent that only checks is started when the others are done.
        let writes = cut.iter().any(|a| !a.reads);
        let cut = cut.into_iter().filter(|a| !(writes && a.has_not_begun()));
        cut.map(|a| a.provider).collect()
    }

    /// What was not sent yet goes back into the message box.
    pub fn take_back_queue(&mut self) {
        if !self.queue.is_empty() {
            let unsent = self.queue.drain(..).chain([self.draft.clone()]);
            let unsent: Vec<_> = unsent.filter(|text| !text.is_empty()).collect();
            self.draft = crate::attach::merge(&unsent);
        }
    }

    pub fn is_listed(&self) -> bool {
        self.trashed_at.is_none() && self.under.is_none()
    }

    pub fn days_left(&self) -> Option<u64> {
        let gone = now_millis().saturating_sub(self.trashed_at?) / DAY;
        Some(TRASH_DAYS.saturating_sub(gone))
    }

    pub fn is_running(&self) -> bool {
        let mut answers = self.turns.iter().flat_map(|t| &t.answers);
        self.busy || answers.any(|a| a.status == AnswerStatus::Running)
    }

    pub fn waiting(&self) -> Option<Waiting> {
        if self.trashed_at.is_some() {
            return None;
        }
        if self.asking {
            return Some(Waiting::Asking);
        }
        if !self.unread || self.is_running() {
            return None;
        }
        if !self.asked().is_empty() {
            return Some(Waiting::Asking);
        }
        let failed = self
            .turns
            .last()
            .is_some_and(|t| t.answers.iter().any(|a| a.status == AnswerStatus::Failed));
        Some(if failed {
            Waiting::Failed
        } else {
            Waiting::Finished
        })
    }

    pub fn working(&self) -> Option<&Answer> {
        let answers = self.turns.last()?.answers.iter();
        answers
            .into_iter()
            .find(|a| a.status == AnswerStatus::Running)
    }

    /// Nothing when there are more questions than one, as one click cannot answer them.
    pub fn choices(&self) -> Vec<String> {
        match <[Asked; 1]>::try_from(self.asked()) {
            Ok([asked]) => asked.choices,
            Err(_) => Vec::new(),
        }
    }

    fn asked(&self) -> Vec<Asked> {
        let answers = self.turns.last().into_iter().flat_map(|t| &t.answers);
        let asked = answers.filter(|a| a.status == AnswerStatus::Done);
        asked
            .map(Answer::asked)
            .find(|asked| !asked.is_empty())
            .unwrap_or_default()
    }

    pub fn files(&self, from: usize) -> Vec<PathBuf> {
        let turns = self.turns.iter().skip(from);
        turns.flat_map(|t| attach::split(&t.prompt).1).collect()
    }

    pub fn other_answers(&self, provider: Provider) -> String {
        let answers = self.turns.last().into_iter().flat_map(|t| &t.answers);
        let others = answers.filter(|a| a.provider != provider && a.has_happened());
        others
            .map(|a| to_model::answer(a.provider, &a.told()) + "\n\n")
            .collect()
    }

    /// Everything said so far, for agents that were not there.
    pub fn whole_story(&self) -> String {
        let mut job = self.clone();
        job.sessions.clear();
        job.turns.push(Turn {
            prompt: String::new(),
            label: None,
            notes: Vec::new(),
            answers: Vec::new(),
        });
        job.news(Provider::Claude).trim().into()
    }

    pub fn news(&self, provider: Provider) -> String {
        let known = self.sessions.get(&provider).map_or(0, |s| s.turns);
        let last = self.turns.len().saturating_sub(1);
        let mut parts = Vec::new();
        for (index, turn) in self.turns.iter().enumerate().skip(known.saturating_sub(1)) {
            let seen = index < known;
            if !seen && index < last {
                parts.push(to_model::question(&turn.prompt));
            }
            if index < last {
                let own = turn
                    .answers
                    .iter()
                    .filter(|a| seen && a.provider == provider);
                let cut = own.map(Answer::cut_short).filter(|why| !why.is_empty());
                parts.extend(cut.map(String::from));
                let answers = turn.answers.iter().filter(|a| a.has_happened());
                parts.extend(
                    answers
                        .filter(|a| !seen || a.provider != provider)
                        .map(|a| to_model::answer(a.provider, &a.told())),
                );
            } else if !seen {
                parts.push(prompt_with_notes(turn));
            }
        }
        let question = parts.pop().unwrap_or_default();
        let mut room = HISTORY;
        let kept = parts.iter().rev().take_while(|part| {
            let fits = part.len() <= room;
            room = room.saturating_sub(part.len());
            fits
        });
        let kept = kept.count();
        let mut parts = parts.split_off(parts.len() - kept);
        parts.push(question);
        parts.join("\n\n")
    }
}

fn prompt_with_notes(turn: &Turn) -> String {
    if turn.notes.is_empty() {
        return turn.prompt.clone();
    }
    let notes = turn.notes.iter();
    let notes = notes.map(|n| (n.source.as_str(), n.text.trim()));
    to_model::with_notes(notes, &turn.prompt)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(provider: Provider, text: &str, status: AnswerStatus) -> Answer {
        Answer {
            text: text.into(),
            status,
            ..Answer::running(provider, Default::default())
        }
    }

    fn turn(prompt: &str, answers: Vec<Answer>) -> Turn {
        Turn {
            prompt: prompt.into(),
            label: None,
            notes: vec![],
            answers,
        }
    }

    #[test]
    fn a_cut_title_is_completed_from_the_first_words() {
        let words = "Menü sayfasının önbelleğini sunucuya taşı ve eski fiyatları temizle";
        let mut job = Job::new(words);
        job.draft = words.into();
        assert!(job.title.ends_with('…'));
        assert_eq!(job.whole_title(), words);
        job.title = "Önbellek".into();
        assert_eq!(job.whole_title(), "Önbellek");
    }

    #[test]
    fn a_new_agent_gets_the_whole_story_and_a_known_one_only_the_news() {
        let mut job = Job::new("ilk");
        job.turns = vec![
            turn(
                "ilk",
                vec![
                    answer(Provider::Claude, "c1", AnswerStatus::Done),
                    answer(Provider::Gemini, "g1", AnswerStatus::Done),
                    answer(Provider::Chatgpt, "yarım", AnswerStatus::Failed),
                ],
            ),
            turn("ikinci", vec![]),
        ];
        let all = job.news(Provider::Chatgpt);
        assert!(all.starts_with("<soru>\nilk"));
        assert!(all.contains("c1") && all.contains("g1") && all.contains("yarım"));
        assert!(all.ends_with("ikinci"));

        let session = Session {
            id: "s".into(),
            turns: 1,
        };
        job.sessions.insert(Provider::Claude, session);
        assert_eq!(
            job.news(Provider::Claude),
            "<cevap model=\"Gemini\">\ng1\n</cevap>\n\n\
             <cevap model=\"ChatGPT\">\nyarım\n(Cevap hatayla yarım kaldı.)\n</cevap>\n\nikinci"
        );
    }

    #[test]
    fn an_agent_with_its_own_session_learns_who_cut_it_short() {
        let mut cut = answer(Provider::Claude, "yarım", AnswerStatus::Stopped);
        cut.stopped_by = Some("Esc".into());
        let mut job = Job::new("ilk");
        job.turns = vec![turn("ilk", vec![cut]), turn("ikinci", vec![])];
        let session = Session {
            id: "s".into(),
            turns: 1,
        };
        job.sessions.insert(Provider::Claude, session);
        let told = |why: &str| format!("{why}\n\nikinci");
        assert_eq!(job.news(Provider::Claude), told(to_model::USER_STOPPED));
        job.turns[0].answers[0].stopped_by = None;
        assert_eq!(job.news(Provider::Claude), told(to_model::CUT_BY_CLOSING));
        job.turns[0].answers[0].status = AnswerStatus::Done;
        assert_eq!(job.news(Provider::Claude), "ikinci");
    }

    #[test]
    fn another_agent_learns_what_was_done_and_how_it_ended() {
        let mut broken = answer(Provider::Claude, "Bakıyorum.", AnswerStatus::Failed);
        broken.error = Some("bağlantı koptu".into());
        broken.steps.push(Step {
            tool: Some(Tool::Run),
            detail: "cargo test".into(),
            failed: true,
            ..Step::said(0, "testler".into())
        });
        let mut job = Job::new("ilk");
        job.turns = vec![turn("ilk", vec![broken]), turn("neden patladı", vec![])];
        let news = job.news(Provider::Gemini);
        assert!(news.contains("- cargo test (hata verdi)"));
        assert!(news.contains("bağlantı koptu"));
        job.turns.pop();
        assert!(job.other_answers(Provider::Gemini).contains("Bakıyorum."));
        assert!(job.other_answers(Provider::Claude).is_empty());
    }

    #[test]
    fn a_long_past_is_cut_but_the_question_stays() {
        let mut job = Job::new("a");
        let long = "x".repeat(HISTORY);
        job.turns = vec![
            turn(
                "eski",
                vec![answer(Provider::Claude, &long, AnswerStatus::Done)],
            ),
            turn(
                "yeni",
                vec![answer(Provider::Claude, "kısa", AnswerStatus::Done)],
            ),
            turn("soru", vec![]),
        ];
        let news = job.news(Provider::Gemini);
        assert!(!news.contains(&long));
        assert!(news.contains("kısa") && news.ends_with("soru"));
    }

    #[test]
    fn the_system_prompt_stays_small() {
        assert!(crate::texts::to_model::SYSTEM_PROMPT.len() < 2800);
    }

    #[test]
    fn the_guide_for_servers_names_the_real_file() {
        let guide = crate::texts::to_model::adding_servers(&"/ev/mcp.json");
        assert!(guide.contains("yol = \"/ev/mcp.json\"") && !guide.contains("{dosya}"));
    }

    #[test]
    fn waiting_puts_failures_first_and_ignores_running() {
        let mut job = Job::new("a");
        job.unread = true;
        job.turns = vec![turn(
            "a",
            vec![answer(Provider::Claude, "x", AnswerStatus::Done)],
        )];
        assert_eq!(job.waiting(), Some(Waiting::Finished));
        job.turns[0]
            .answers
            .push(answer(Provider::Gemini, "", AnswerStatus::Failed));
        assert_eq!(job.waiting(), Some(Waiting::Failed));
        job.turns[0].answers[0].status = AnswerStatus::Running;
        assert_eq!(job.waiting(), None);
        job.turns[0].answers[0].status = AnswerStatus::Done;
        job.unread = false;
        assert_eq!(job.waiting(), None);
    }
}
