//! Looks for what the user forgot, prepares it, and brings back one decision at a time.
use crate::texts::{to_model, to_user};
use crate::{
    agents::{self, Agents, Event, Request},
    alarm::{self, Alarm},
    model::{Job, Provider, Waiting, now_millis},
    store::{Store, write_json},
    watch::Watch,
};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

const MINUTE: u64 = 60 * 1000;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
const SNOOZE: [u64; 4] = [HOUR, DAY, 3 * DAY, 7 * DAY];
/// Background questions cost the user's subscription, so they are rationed.
const PER_DAY: u32 = 6;
const APART: u64 = 90 * MINUTE;
const LOOK_BACK: u64 = 14 * DAY;
const JOBS: usize = 20;
const LISTED: usize = 30;
/// Earlier questions of a job told in short, so that a topic is seen wherever it was talked about.
const EARLIER: usize = 8;
/// Alarms the helper looks into by itself in one day; the rest are only shown.
const CHECKS_PER_DAY: u32 = 10;
/// An alarm that comes back within this time is the same trouble.
const SAME_TROUBLE: u64 = HOUR;
const PAST: usize = 40;
const LIMIT: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    #[serde(rename = "ad")]
    pub label: String,
    #[serde(rename = "istek")]
    pub prompt: String,
    #[serde(rename = "klasor", default)]
    pub folder: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reminder {
    #[serde(rename = "soru")]
    pub text: String,
    #[serde(rename = "secenekler", default)]
    pub choices: Vec<Choice>,
    #[serde(rename = "is", default)]
    pub job: Option<String>,
    /// When the helper read the jobs; what happened later is unknown to it.
    #[serde(default)]
    pub seen: u64,
    #[serde(default)]
    due: u64,
    #[serde(default)]
    snoozed: usize,
    /// The user asked to be told when it is due.
    #[serde(default)]
    ring: bool,
    /// The user wanted this one, so going on with its job does not settle it.
    #[serde(default)]
    asked_for: bool,
    /// Alarms this is about; empty for everything else.
    #[serde(default)]
    pub alarms: Vec<Alarm>,
    /// The helper has already looked into these alarms.
    #[serde(default)]
    checked: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Follow {
    reminders: Vec<Reminder>,
    past: Vec<String>,
    asked_at: u64,
    day: u64,
    asked_today: u32,
    checked_today: u32,
    /// Alarms already told, and when each was last heard.
    heard: BTreeMap<String, u64>,
    /// How to look into alarms on this user's servers.
    #[serde(skip)]
    pub guide: String,
}

impl Reminder {
    /// The question as the user sees it, for the helper that asked it.
    pub fn told(&self) -> String {
        let choices = self.choices.iter();
        let choices: Vec<_> = choices
            .map(|c| to_model::choice(&c.label, &c.prompt))
            .collect();
        let job = self.job.as_deref().unwrap_or_default();
        to_model::shown_question(&self.text, job, &choices.join("\n"))
    }

    /// The user has gone on with the job by themselves, or thrown it away.
    pub fn is_stale(&self, jobs: &[Job]) -> bool {
        let job = jobs.iter().find(|j| self.job.as_ref() == Some(&j.id));
        if self.asked_for {
            return job.is_some_and(|j| j.trashed_at.is_some());
        }
        job.is_some_and(|j| j.is_running() || j.trashed_at.is_some() || j.updated_at > self.seen)
    }
}

impl Follow {
    pub fn load(root: &Path) -> Self {
        let data = fs::read(root.join("takip.json")).unwrap_or_default();
        let mut follow: Self = serde_json::from_slice(&data).unwrap_or_default();
        follow.guide = alarm::guide(root);
        follow
    }

    pub fn save(&self, root: &Path) -> Result<()> {
        write_json(&root.join("takip.json"), self)
    }

    /// The one thing to show now.
    pub fn current(&self) -> Option<&Reminder> {
        self.due().map(|ix| &self.reminders[ix])
    }

    /// Alarms come before everything else.
    fn due(&self) -> Option<usize> {
        let now = now_millis();
        let due = self
            .reminders
            .iter()
            .enumerate()
            .filter(|(_, r)| r.due <= now);
        due.min_by_key(|(ix, r)| (r.alarms.is_empty(), *ix))
            .map(|(ix, _)| ix)
    }

    /// Takes in what is ringing now. Returns what to tell the user, if anything is new.
    pub fn hear(&mut self, ringing: &[Alarm]) -> Option<String> {
        let now = now_millis();
        let rings = |id: &str| ringing.iter().any(|a| a.id == id);
        for reminder in self.reminders.iter_mut().filter(|r| !r.alarms.is_empty()) {
            reminder.alarms.retain(|a| rings(&a.id));
            if reminder.alarms.is_empty() {
                reminder.due = u64::MAX;
            }
        }
        self.reminders.retain(|r| r.due != u64::MAX);
        self.heard
            .retain(|id, last| rings(id) || now < last.saturating_add(SAME_TROUBLE));
        let new: Vec<Alarm> = ringing
            .iter()
            .filter(|a| !self.heard.contains_key(&a.id))
            .cloned()
            .collect();
        for alarm in ringing {
            self.heard.insert(alarm.id.clone(), now);
        }
        let first = new.first()?;
        let text = match new.len() {
            1 => to_user::alarm(&first.text),
            count => to_user::alarms(count, &first.text),
        };
        let old = self.reminders.iter().position(|r| !r.alarms.is_empty());
        let mut alarms = new;
        alarms.extend(
            old.map(|ix| self.reminders.remove(ix).alarms)
                .unwrap_or_default(),
        );
        self.reminders.push(Reminder {
            text: text.clone(),
            choices: vec![Choice {
                label: to_user::LOOK_INTO_IT.into(),
                prompt: to_model::find_alarm_cause(&lines(&alarms), &self.guide),
                folder: None,
            }],
            job: None,
            seen: now,
            due: 0,
            snoozed: 0,
            ring: false,
            asked_for: false,
            alarms,
            checked: false,
        });
        Some(text)
    }

    /// The task for looking into new alarms, once per batch.
    pub fn alarm_brief(&mut self) -> Option<String> {
        self.new_day();
        if self.checked_today >= CHECKS_PER_DAY {
            return None;
        }
        let mut reminders = self.reminders.iter_mut();
        let reminder = reminders.find(|r| !r.alarms.is_empty() && !r.checked)?;
        reminder.checked = true;
        self.checked_today += 1;
        Some(to_model::alarm_task(&lines(&reminder.alarms), &self.guide))
    }

    /// Puts the helper's findings where the bare alarm was, if it still rings.
    pub fn explain(&mut self, found: Reminder) {
        let mut reminders = self.reminders.iter_mut();
        if let Some(reminder) = reminders.find(|r| r.checked && !r.alarms.is_empty()) {
            reminder.text = found.text;
            reminder.choices = found.choices;
        }
    }

    fn new_day(&mut self) {
        let day = now_millis() / DAY;
        if self.day != day {
            (self.day, self.asked_today, self.checked_today) = (day, 0, 0);
        }
    }

    pub fn may_ask(&self, jobs: &[Job]) -> bool {
        let now = now_millis();
        let changed = jobs.iter().any(|j| j.updated_at > self.asked_at);
        let left = self.day != now / DAY || self.asked_today < PER_DAY;
        let new_day = self.day != now / DAY;
        self.current().is_none()
            && left
            && (changed || new_day)
            && now >= self.asked_at.saturating_add(APART)
    }

    pub fn asked(&mut self) {
        self.new_day();
        self.asked_today += 1;
        self.asked_at = now_millis();
    }

    pub fn add(&mut self, reminder: Reminder) {
        self.past.push(reminder.text.clone());
        let extra = self.past.len().saturating_sub(PAST);
        self.past.drain(..extra);
        self.reminders.push(reminder);
    }

    /// Something the user wants to hear about later.
    pub fn remind(&mut self, remind: Remind) {
        self.reminders.push(Reminder {
            text: remind.text.clone(),
            choices: vec![Choice {
                label: to_user::LET_US_DO_IT.into(),
                prompt: remind.text,
                folder: None,
            }],
            job: remind.job.filter(|id| !id.is_empty()),
            seen: now_millis(),
            due: now_millis().saturating_add(remind.minutes.saturating_mul(MINUTE)),
            snoozed: 0,
            ring: true,
            asked_for: true,
            alarms: Vec::new(),
            checked: false,
        });
    }

    /// What has just come due, once.
    pub fn ring(&mut self) -> Option<String> {
        let now = now_millis();
        let mut reminders = self.reminders.iter_mut();
        let reminder = reminders.find(|r| r.ring && r.due <= now)?;
        reminder.ring = false;
        Some(reminder.text.clone())
    }

    /// Lets go of what the user has already dealt with. True when something went.
    pub fn drop_stale(&mut self, jobs: &[Job]) -> bool {
        let before = self.reminders.len();
        self.reminders.retain(|r| !r.is_stale(jobs));
        self.reminders.len() != before
    }

    /// Takes the shown reminder away for good.
    pub fn take(&mut self) -> Option<Reminder> {
        let ix = self.due()?;
        Some(self.reminders.remove(ix))
    }

    /// Takes the shown reminder away for good and remembers what the user said to it.
    pub fn settle(&mut self, words: &str) {
        if let Some(reminder) = self.take() {
            self.past.retain(|past| *past != reminder.text);
            let words = head(words, 200);
            self.past
                .push(to_model::answered_before(&reminder.text, &words));
        }
    }

    /// An ignored reminder comes back later and later, but it does come back.
    pub fn snooze(&mut self) {
        if let Some(mut reminder) = self.take() {
            reminder.due = now_millis() + SNOOZE[reminder.snoozed.min(SNOOZE.len() - 1)];
            reminder.snoozed += 1;
            self.reminders.push(reminder);
        }
    }

    /// Everything the agent needs to know, in a few thousand tokens.
    pub fn brief(&self, jobs: &[Job], store: &Store) -> String {
        let since = now_millis().saturating_sub(LOOK_BACK);
        let mut parts = vec![to_model::HELPER_TASK.to_string()];
        let live = jobs
            .iter()
            .filter(|j| j.trashed_at.is_none() && !j.is_running());
        for job in live
            .filter(|j| j.is_parked() || (j.updated_at > since && !was_let_go(j)))
            .take(JOBS)
        {
            let whole = match job.archived {
                true => store.archived_job(&job.id).ok(),
                false => None,
            };
            parts.push(describe(whole.as_ref().unwrap_or(job)));
        }
        if !self.past.is_empty() {
            parts.push(to_model::asked_before(&self.past.join("\n")));
        }
        parts.join("\n\n")
    }
}

fn lines(alarms: &[Alarm]) -> String {
    let lines: Vec<_> = alarms.iter().map(Alarm::line).collect();
    lines.join("\n")
}

/// The user stopped its last answer and left it there.
fn was_let_go(job: &Job) -> bool {
    let last = job.turns.last();
    last.is_some_and(|turn| {
        let mut answers = turn.answers.iter();
        !turn.answers.is_empty() && answers.all(|a| a.stopped_by.is_some())
    })
}

fn describe(job: &Job) -> String {
    let days = now_millis().saturating_sub(job.updated_at) / DAY;
    let folder = job.folder.as_ref().map(|f| f.display().to_string());
    let mut rest = String::new();
    if job.is_parked() {
        rest.push_str(&to_model::put_aside(&head(&job.draft, 600)));
    }
    if let Some((turn, earlier)) = job.turns.split_last() {
        let skipped = earlier.len().saturating_sub(EARLIER);
        let earlier = earlier[skipped..].iter().map(|t| head(&t.prompt, 120));
        let earlier: Vec<_> = earlier.map(|prompt| prompt.replace('\n', " ")).collect();
        if !earlier.is_empty() {
            rest.push_str(&to_model::earlier_requests(&earlier.join("\n- ")));
        }
        rest.push_str(&to_model::last_request(&head(&turn.prompt, 300)));
        match turn.answers.iter().find(|a| !a.text.is_empty()) {
            Some(answer) => rest.push_str(&to_model::end_of_answer(&tail(&answer.words(), 500))),
            None => rest.push_str(to_model::NO_ANSWER_CAME),
        }
    }
    let folder = folder.unwrap_or_default();
    to_model::job(&job.id, days, &folder, &job.title, &rest)
}

fn head(text: &str, limit: usize) -> String {
    text.trim().chars().take(limit).collect()
}

fn tail(text: &str, limit: usize) -> String {
    let count = text.trim().chars().count();
    text.trim()
        .chars()
        .skip(count.saturating_sub(limit))
        .collect()
}

/// Something the helper offers to do; the user presses it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Offer {
    #[serde(rename = "ad")]
    pub label: String,
    #[serde(rename = "istek", default)]
    pub prompt: String,
    #[serde(rename = "is", default)]
    pub job: Option<String>,
    #[serde(rename = "klasor", default)]
    pub folder: Option<PathBuf>,
    #[serde(rename = "hemen", default)]
    now: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Remind {
    #[serde(rename = "ne")]
    pub text: String,
    #[serde(rename = "dakika")]
    pub minutes: u64,
    #[serde(rename = "is", default)]
    pub job: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Reply {
    #[serde(rename = "secenekler")]
    pub offers: Vec<Offer>,
    #[serde(rename = "hatirlat")]
    pub remind: Option<Remind>,
    /// The user gave a clear order; the first offer starts without a press.
    #[serde(rename = "hemen")]
    pub now: bool,
    /// The question on the screen is settled.
    #[serde(rename = "soru_bitti")]
    pub settled: bool,
}

fn split(text: &str) -> (&str, &str) {
    let start = match text.starts_with('{') {
        true => Some(0),
        false => text.rfind("\n{").map(|ix| ix + 1),
    };
    let (words, rest) = text.split_at(start.unwrap_or(text.len()));
    let words = words.trim_end();
    let words = words.strip_suffix("```json").unwrap_or(words);
    (words.trim(), rest)
}

/// The words of a reply without the line meant for Masa.
pub fn shown(text: &str) -> &str {
    split(text).0
}

pub fn reply(text: &str) -> Reply {
    let rest = split(text).1;
    let mut values = serde_json::Deserializer::from_str(rest).into_iter::<Reply>();
    let mut reply = values.next().and_then(Result::ok).unwrap_or_default();
    reply.offers.truncate(3);
    // Agents write the mark on the offer as often as beside it.
    reply.now |= reply.offers.first().is_some_and(|offer| offer.now);
    reply
}

/// What is going on in Masa right now, a line each.
pub fn state(jobs: &[Job], watches: &[Watch], alarms: &[Alarm], limits: &str) -> String {
    let now = now_millis();
    let mut live: Vec<_> = jobs.iter().filter(|j| j.trashed_at.is_none()).collect();
    live.sort_by_key(|j| {
        let busy = j.is_running() || j.waiting().is_some();
        (!busy, std::cmp::Reverse(j.updated_at))
    });
    let jobs = live.into_iter().take(LISTED).map(|job| {
        let state = match job.waiting() {
            _ if job.is_running() => to_user::WRITING,
            Some(Waiting::Asking) => to_user::ASKING,
            Some(Waiting::Failed) => to_user::FAILED,
            Some(Waiting::Finished) => to_model::NOT_READ_YET,
            None if job.is_parked() => to_user::PARKED,
            None => to_model::QUIET,
        };
        let ago = to_user::ago(now.saturating_sub(job.updated_at));
        let folder = job.folder.as_ref().map(|f| f.display().to_string());
        let folder = folder.unwrap_or_default();
        format!("{} | {} | {state} | {ago} | {folder}", job.id, job.title)
    });
    let watches = watches
        .iter()
        .map(|w| format!("{} ({}, {})", w.reason, to_user::watch_pace(w), w.job));
    to_model::state(
        &jobs.collect::<Vec<_>>().join("\n"),
        &watches.collect::<Vec<_>>().join("\n"),
        &lines(alarms),
        limits,
    )
}

/// One turn of the talk on the empty desk.
pub async fn talk(
    agents: Agents,
    provider: Provider,
    model: String,
    session: Option<String>,
    prompt: String,
    events: async_channel::Sender<Event>,
) {
    let system = match crate::store::manners(&agents.root) {
        Some(manners) => to_model::with_manners(&manners, to_model::HELPER_TALK),
        None => to_model::HELPER_TALK.into(),
    };
    let request = Request {
        job: "takip".into(),
        provider,
        model,
        session,
        system,
        prompt,
        files: Vec::new(),
        folder: agents.root.join("takip"),
        reads: false,
        patience: None,
    };
    let (_, silent) = async_channel::bounded(1);
    agents::run(agents, request, silent, events).await;
}

/// Runs in its own folder; anything that would need permission is refused.
pub async fn look(
    agents: Agents,
    provider: Provider,
    model: String,
    brief: String,
) -> Result<Option<Reminder>> {
    parse(&ask(agents, provider, model, brief, false, LIMIT).await?)
}

const NAMING: Duration = Duration::from_secs(90);
/// How much of each side of a talk its name is made from.
const TOLD: usize = 1200;

/// What the job is about in a few words; `None` while that is not clear yet.
pub async fn name(
    agents: Agents,
    provider: Provider,
    model: String,
    talk: String,
) -> Result<Option<String>> {
    let brief = to_model::name_job(&talk);
    let text = ask(agents, provider, model, brief, true, NAMING).await?;
    Ok(name_in(&text))
}

fn name_in(text: &str) -> Option<String> {
    let json = text.get(text.find('{')?..=text.rfind('}')?)?;
    let value: Value = serde_json::from_str(json).ok()?;
    let words: Vec<_> = value["baslik"].as_str()?.split_whitespace().collect();
    let name = words.join(" ");
    let name = name.trim_end_matches('.');
    (!name.is_empty() && name.chars().count() <= 70).then(|| name.to_string())
}

/// The beginning of a job and where it is now.
pub fn talk_to_name(job: &Job) -> String {
    let cut = |text: &str| text.chars().take(TOLD).collect::<String>();
    let mut turns: Vec<_> = job.turns.iter().collect();
    if turns.len() > 2 {
        turns.drain(1..turns.len() - 1);
    }
    let mut told = Vec::new();
    for turn in turns {
        told.push(format!("Kullanıcı: {}", cut(turn.heading())));
        if let Some(answer) = turn.answers.iter().find(|a| !a.text.is_empty()) {
            told.push(format!("Ajan: {}", cut(&answer.text)));
        }
    }
    told.join("\n\n")
}

async fn ask(
    agents: Agents,
    provider: Provider,
    model: String,
    brief: String,
    reads: bool,
    limit: Duration,
) -> Result<String> {
    let (tx, rx) = async_channel::unbounded();
    let request = Request {
        job: "takip".into(),
        provider,
        model,
        session: None,
        system: to_model::HELPER.into(),
        prompt: brief,
        files: Vec::new(),
        folder: agents.root.join("takip"),
        reads,
        patience: None,
    };
    let listen = async {
        let mut text = String::new();
        while let Ok(event) = rx.recv().await {
            match event {
                Event::Text(more) => text.push_str(&more),
                Event::Done => return Ok(text),
                Event::Failed(error) | Event::Limited { error, .. } => bail!(error),
                _ => {}
            }
        }
        bail!(to_user::HELPER_SILENT)
    };
    let (_, silent) = async_channel::bounded(1);
    let work = async { tokio::join!(agents::run(agents, request, silent, tx), listen).1 };
    tokio::time::timeout(limit, work)
        .await
        .context(to_user::HELPER_TOO_LONG)?
}

fn parse(text: &str) -> Result<Option<Reminder>> {
    let starts = text.match_indices('{').map(|(ix, _)| ix);
    let mut found = starts.filter_map(|ix| {
        let mut values = serde_json::Deserializer::from_str(&text[ix..]).into_iter::<Value>();
        serde_json::from_value::<Reminder>(values.next()?.ok()?).ok()
    });
    let mut reminder = found.next_back().context(to_user::HELPER_UNCLEAR)?;
    (reminder.due, reminder.snoozed) = (0, 0);
    reminder.choices.truncate(3);
    reminder.job = reminder.job.filter(|id| !id.is_empty());
    let empty = reminder.text.trim().is_empty() || reminder.choices.is_empty();
    Ok((!empty).then_some(reminder))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ANSWER: &str = "Baktım, {hazır}.\n```json\n{\"soru\":\"PR iki gündür duruyor. Bakayım mı?\",\"secenekler\":[{\"ad\":\"Bak\",\"istek\":\"PR'a bak\"}],\"is\":\"\"}\n```";

    #[test]
    fn a_name_is_taken_only_when_there_is_one() {
        let said = "Tamam:\n```json\n{\"baslik\": \"Kahve menüsü  sayfası.\"}\n```";
        assert_eq!(name_in(said).as_deref(), Some("Kahve menüsü sayfası"));
        assert_eq!(name_in("{\"baslik\":\"\"}"), None);
        assert_eq!(name_in("Merhaba, ne yapalım?"), None);
    }

    #[test]
    fn reads_the_decision_at_the_end_of_the_answer() {
        let reminder = parse(ANSWER).unwrap().unwrap();
        assert_eq!(reminder.choices[0].label, "Bak");
        assert_eq!(reminder.job, None);
        assert_eq!(parse("{\"soru\":\"\"}").unwrap(), None);
        assert!(parse("bir şey bulamadım").is_err());
    }

    #[test]
    fn an_ignored_reminder_leaves_now_and_waits_its_turn() {
        let mut follow = Follow::default();
        let jobs = [Job::new("a")];
        assert!(follow.may_ask(&jobs));
        follow.asked();
        assert!(!follow.may_ask(&jobs));
        follow.asked_at = 0;
        follow.add(parse(ANSWER).unwrap().unwrap());
        assert!(!follow.may_ask(&jobs), "bir soru varken yenisi aranmaz");
        follow.snooze();
        assert!(follow.current().is_none());
        assert!(follow.reminders[0].due > now_millis() + 59 * MINUTE);
        assert!(follow.may_ask(&jobs));
        follow.asked_today = PER_DAY;
        assert!(!follow.may_ask(&jobs));
        follow.reminders[0].due = 0;
        assert!(follow.current().is_some());
    }

    #[test]
    fn an_alarm_is_told_once_goes_first_and_leaves_when_it_stops() {
        let alarm = |id: &str| Alarm {
            id: id.into(),
            text: format!("{id} bozuk"),
            ..Default::default()
        };
        let mut follow = Follow::default();
        follow.add(parse(ANSWER).unwrap().unwrap());
        assert_eq!(follow.hear(&[alarm("a")]).unwrap(), "Alarm: a bozuk");
        assert_eq!(follow.current().unwrap().alarms.len(), 1);
        assert_eq!(follow.hear(&[alarm("a")]), None);
        assert!(follow.alarm_brief().unwrap().contains("a bozuk"));
        assert_eq!(follow.alarm_brief(), None);
        follow.explain(parse(ANSWER).unwrap().unwrap());
        assert!(follow.current().unwrap().text.starts_with("PR"));

        assert!(follow.hear(&[alarm("a"), alarm("b")]).is_some());
        assert_eq!(follow.current().unwrap().alarms.len(), 2);
        assert!(follow.alarm_brief().is_some());
        follow.hear(&[]);
        assert!(follow.current().unwrap().alarms.is_empty());
        assert_eq!(follow.hear(&[alarm("a")]), None, "gidip gelen aynı derttir");
        follow.heard.clear();
        assert!(follow.hear(&[alarm("a")]).is_some());
    }

    #[test]
    fn what_the_user_stopped_or_settled_is_not_asked_again() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap();
        let job = |by: Option<&str>| {
            let answer = json!({ "provider": "claude", "model": "", "text": "", "status": "stopped", "stopped_by": by });
            let earlier = json!({ "prompt": "yedeklere bak", "answers": [] });
            let last = json!({ "prompt": "ödemeye bak", "answers": [answer] });
            let mut job = Job::new("ödeme");
            job.turns = serde_json::from_value(json!([earlier, last])).unwrap();
            job
        };
        let mut follow = Follow::default();
        assert!(
            !follow
                .brief(&[job(Some("Durdur"))], &store)
                .contains("ödemeye bak")
        );
        let brief = follow.brief(&[job(None)], &store);
        assert!(brief.contains("ödemeye bak") && brief.contains("yedeklere bak"));

        follow.add(parse(ANSWER).unwrap().unwrap());
        follow.settle("baktık ya");
        assert!(follow.current().is_none() && follow.past.len() == 1);
        assert!(follow.past[0].starts_with("PR") && follow.past[0].ends_with("baktık ya"));
    }

    #[test]
    fn the_brief_carries_parked_thoughts_and_open_ends() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap();
        let mut parked = Job::new("fatura");
        parked.draft = "faturayı sor".into();
        let mut trashed = Job::new("çöpteki");
        trashed.trashed_at = Some(1);
        let brief = Follow::default().brief(&[parked, trashed], &store);
        assert!(brief.contains("Sonraya bıraktı: faturayı sor"));
        assert!(!brief.contains("çöpteki"));
    }
}

#[cfg(test)]
mod reply_tests {
    use super::*;

    #[test]
    fn a_reply_carries_words_offers_and_a_reminder() {
        let text = "Mail bekliyor.\n{\"secenekler\":[{\"ad\":\"Aç\",\"is\":\"7\"}],\"hatirlat\":{\"ne\":\"maile bak\",\"dakika\":5}}";
        assert_eq!(shown(text), "Mail bekliyor.");
        assert_eq!(shown("Mail bekliyor.\n{\"sec"), "Mail bekliyor.");
        let reply = reply(text);
        assert_eq!(reply.offers[0].job.as_deref(), Some("7"));
        let mut follow = Follow::default();
        follow.remind(reply.remind.unwrap());
        assert!(follow.current().is_none() && follow.ring().is_none());
        follow.reminders[0].due = 0;
        assert_eq!(follow.ring().as_deref(), Some("maile bak"));
        assert!(follow.ring().is_none());
        assert_eq!(follow.current().unwrap().text, "maile bak");
        assert_eq!(super::reply("yalnız söz"), Reply::default());
        assert!(super::reply("{\"secenekler\":[{\"ad\":\"Yap\",\"hemen\":true}]}").now);
    }
}
