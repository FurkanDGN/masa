use crate::attach;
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

    /// File name of the program that answers for this provider.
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

/// One step of a drawing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    pub file: PathBuf,
    /// Width over height.
    pub ratio: f32,
    #[serde(default)]
    pub caption: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drawing {
    pub title: String,
    pub pictures: Vec<Picture>,
}

/// What kind of thing an agent did.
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
    Other,
}

/// Something that happened in the middle of an answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// How much of the answer was written by then, in bytes.
    pub at: usize,
    /// `None` when the user said something.
    #[serde(default)]
    pub tool: Option<Tool>,
    /// The short text: a file, what a command is for, or the user's words.
    pub what: String,
    /// All of it: the whole command or input.
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub output: String,
    #[serde(default)]
    pub failed: bool,
    /// The agent went on without waiting for it.
    #[serde(default)]
    pub behind: bool,
    #[serde(skip)]
    pub id: String,
    #[serde(skip)]
    pub running: bool,
    /// Counted once, when first shown.
    #[serde(skip)]
    pub lines: OnceLock<Option<Lines>>,
}

impl Step {
    /// How much of a file it wrote, if that is known.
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

    /// Whether `detail` is for a shell. A watch and a call to a server share `Tool::Other`, but
    /// the call has its name in the first line and its input below.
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub provider: Provider,
    pub model: String,
    pub text: String,
    pub status: AnswerStatus,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub saved: bool,
    /// Another agent of the same question may change things, this one only reads.
    #[serde(default)]
    pub reads: bool,
    /// It looks for mistakes in the answer of the one that did the changes.
    #[serde(default)]
    pub checks: bool,
    #[serde(default)]
    pub drawings: Vec<Drawing>,
    /// The key or button that stopped it.
    #[serde(default)]
    pub stopped_by: Option<String>,
    /// What the agent did and what the user said while it worked.
    #[serde(default)]
    pub steps: Vec<Step>,
}

impl Answer {
    pub fn running(provider: Provider, model: String) -> Self {
        Self {
            provider,
            model,
            text: String::new(),
            status: AnswerStatus::Running,
            error: None,
            saved: false,
            reads: false,
            checks: false,
            drawings: Vec::new(),
            stopped_by: None,
            steps: Vec::new(),
        }
    }

    /// The text with its figures told in words.
    pub fn words(&self) -> String {
        crate::figure::plain_text(&self.text)
    }

    /// The answer with what the user said in between, for an agent that was not there.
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

    /// A command still runs that the agent does not wait for.
    pub fn works_behind(&self) -> bool {
        self.steps.iter().any(|s| s.behind && s.running)
    }

    /// All an agent that was not there has to know: the words, what was done and how it ended.
    pub fn told(&self) -> String {
        let done: Vec<_> = self.steps.iter().filter(|s| s.tool.is_some()).collect();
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

    /// Why it ends in the middle, for an agent that would take it for its own doing.
    pub fn cut_short(&self) -> &'static str {
        match (self.status, &self.stopped_by) {
            (AnswerStatus::Stopped, Some(_)) => to_model::USER_STOPPED,
            (AnswerStatus::Stopped, None) => to_model::CUT_BY_CLOSING,
            _ => "",
        }
    }

    /// Finished one way or another, with something to show for it.
    fn has_happened(&self) -> bool {
        let empty = self.text.trim().is_empty() && self.steps.is_empty();
        self.status != AnswerStatus::Running && !empty
    }

    /// A check that never began, because there was no finished answer to look at.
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
    /// What the user picked, when the prompt itself was written for the agent.
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub notes: Vec<Note>,
    pub answers: Vec<Answer>,
}

/// An agent's own copy of the conversation, continued instead of sent again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    /// How many turns this session already knows.
    pub turns: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub title: String,
    /// The title says what the job is about, not only how it began.
    #[serde(default)]
    pub named: bool,
    pub updated_at: u64,
    #[serde(default)]
    pub unread: bool,
    /// Text typed for this job but not sent yet.
    #[serde(default)]
    pub draft: String,
    /// Said while an answer was coming, not read by an agent yet.
    #[serde(default)]
    pub queue: Vec<String>,
    /// What the user did on the screen that the agent has not been told.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub untold: Vec<String>,
    #[serde(default)]
    pub turns: Vec<Turn>,
    #[serde(default)]
    pub sessions: BTreeMap<Provider, Session>,
    /// Folder the agents may change; `None` is Masa's own work folder.
    #[serde(default)]
    pub folder: Option<PathBuf>,
    /// Only the title is loaded; the turns are still in the archive.
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub trashed_at: Option<u64>,
    /// An agent is waiting for permission.
    #[serde(skip)]
    pub asking: bool,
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

/// Longest history, in bytes, given to an agent that joins late. The newest part stays.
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
    /// The short text for the screen.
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
            id: format!("{now:x}-{:x}", std::process::id()),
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
            archived: false,
            trashed_at: None,
            asking: false,
        }
    }

    /// The title, with the end that did not fit into it when it came from the first words.
    pub fn whole_title(&self) -> String {
        let line = self.turns.first().map(|turn| first_line(&turn.prompt));
        let line = line.unwrap_or_else(|| first_line(&self.draft));
        match title_from(&line) == self.title {
            true => line,
            false => self.title.clone(),
        }
    }

    /// A thought put aside: nothing has been asked yet.
    pub fn is_parked(&self) -> bool {
        self.turns.is_empty() && !self.archived
    }

    /// Days before a trashed job is deleted for good.
    pub fn days_left(&self) -> Option<u64> {
        let gone = now_millis().saturating_sub(self.trashed_at?) / DAY;
        Some(TRASH_DAYS.saturating_sub(gone))
    }

    pub fn is_running(&self) -> bool {
        self.turns
            .iter()
            .flat_map(|t| &t.answers)
            .any(|a| a.status == AnswerStatus::Running)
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
        if !self.choices().is_empty() {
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

    /// The answer being written now.
    pub fn working(&self) -> Option<&Answer> {
        let answers = self.turns.last()?.answers.iter();
        answers
            .into_iter()
            .find(|a| a.status == AnswerStatus::Running)
    }

    /// What the user can answer the agent with.
    pub fn choices(&self) -> Vec<String> {
        let answers = self.turns.last().into_iter().flat_map(|t| &t.answers);
        let mut asked = answers.filter(|a| a.status == AnswerStatus::Done);
        asked
            .find_map(|a| Some(crate::figure::choices(&a.text)).filter(|c| !c.is_empty()))
            .unwrap_or_default()
    }

    /// What the user added, from this turn on.
    pub fn files(&self, from: usize) -> Vec<PathBuf> {
        let turns = self.turns.iter().skip(from);
        turns.flat_map(|t| attach::split(&t.prompt).1).collect()
    }

    /// What the others said to the last question, for one that goes on with its own answer.
    pub fn beside(&self, provider: Provider) -> String {
        let answers = self.turns.last().into_iter().flat_map(|t| &t.answers);
        let others = answers.filter(|a| a.provider != provider && a.has_happened());
        others
            .map(|a| to_model::answer(a.provider, &a.told()) + "\n\n")
            .collect()
    }

    /// What this provider has not seen yet: the question, and what the others said meanwhile.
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
            ..Answer::running(provider, "m".into())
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
        assert!(job.beside(Provider::Gemini).contains("Bakıyorum."));
        assert!(job.beside(Provider::Claude).is_empty());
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
        assert!(crate::texts::to_model::SYSTEM_PROMPT.len() < 2300);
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
