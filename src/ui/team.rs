//! Agents that work together: sub-agents of a chat and swarms.
use super::{
    view::{breathing_dot, dot, last_words, provider_color, words},
    *,
};
use crate::{
    agents::SUGGESTION,
    approval::Sent,
    attach,
    board::{self, Board, Entry, MASA, Post, USER},
    model::{Swarm, Tool, Under},
};
use gpui_kit::{
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Disableable as _, Icon, IconName, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
        tooltip::Tooltip,
        v_flex,
    },
    prelude::FluentBuilder as _,
};
use tokio::sync::oneshot;

const SUB_AGENTS: usize = 6;
const MOST: usize = 8;
const SHORTEST: u64 = 15;
const LONGEST: u64 = 480;
const MORE_TIME: u64 = 30;
/// Agents calling each other must come to an end.
const CALLS: u32 = 20;
const MINUTE: u64 = 60_000;
const SIDE: f32 = 264.;
const LEAST: usize = 2;

pub(super) struct Away {
    parent: String,
    agents: Vec<String>,
    reply: Option<oneshot::Sender<String>>,
}

/// The agents picked for a swarm that is not started yet.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Crew {
    pub counts: [usize; 3],
    pub minutes: u64,
}

impl Crew {
    fn size(&self) -> usize {
        self.counts.iter().sum()
    }

    /// Only agents that are installed, and neither too few nor too many.
    fn fit(mut self, here: [bool; 3]) -> Self {
        for (count, here) in self.counts.iter_mut().zip(here) {
            *count = if here { *count } else { 0 };
        }
        while self.size() > MOST {
            if let Some(most) = self.counts.iter_mut().max() {
                *most -= 1;
            }
        }
        while self.size() < LEAST && here.contains(&true) {
            let fewest = self.counts.iter_mut().zip(here).filter(|(_, here)| *here);
            if let Some((count, _)) = fewest.min_by_key(|(count, _)| **count) {
                *count += 1;
            }
        }
        self.minutes = self.minutes.clamp(SHORTEST, LONGEST);
        self
    }
}

pub(super) struct Suggestion {
    goal: String,
    crew: Crew,
}

pub(super) fn suggestion(step: &Step) -> Option<Suggestion> {
    let input = step.detail.strip_prefix(SUGGESTION)?;
    let input: serde_json::Value = serde_json::from_str(input).ok()?;
    let goal = input["hedef"].as_str()?.trim();
    // Models send numbers both as numbers and as text.
    let number = |name: &str| {
        let text = input[name]
            .as_str()
            .and_then(|text| text.trim().parse().ok());
        input[name].as_u64().or(text)
    };
    let count = |name| number(name).unwrap_or(0).min(MOST as u64) as usize;
    (!goal.is_empty()).then(|| Suggestion {
        goal: goal.into(),
        crew: Crew {
            counts: ["claude", "chatgpt", "gemini"].map(count),
            minutes: number("dakika").unwrap_or(60),
        },
    })
}

fn team_box(title: &'static str, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    v_flex()
        .w_full()
        .flex_shrink_0()
        .text_sm()
        .text_color(muted)
        .my_1()
        .p_1()
        .rounded(cx.theme().radius * 1.5)
        .bg(cx.theme().foreground.opacity(0.05))
        .child(div().px_2().py_1().text_xs().child(title))
}

#[derive(Default)]
pub(super) struct Boards {
    seen: HashMap<String, (u64, Vec<Entry>)>,
    /// From which line on a stopped agent can be called back.
    rests: HashMap<String, usize>,
    calls: HashMap<String, u32>,
}

impl Workspace {
    fn team_of(&self, id: &str) -> Vec<&Job> {
        let mut team: Vec<_> = self
            .jobs
            .iter()
            .filter(|job| job.under.as_ref().is_some_and(|u| u.job == id))
            .collect();
        team.sort_by(|a, b| a.id.cmp(&b.id));
        team
    }

    pub fn working_under(&self, id: &str) -> Vec<String> {
        let team = self.team_of(id).into_iter().filter(|j| j.is_running());
        team.map(|job| job.id.clone()).collect()
    }

    /// The chat that the user follows for this agent.
    pub(super) fn head_of(&self, id: &str) -> String {
        let under = self.job(id).and_then(|job| job.under.as_ref());
        under.map_or(id, |under| under.job.as_str()).to_string()
    }

    pub(super) fn team_for(&self, job: &Job) -> agents::Team {
        match &job.under {
            None => agents::Team::Leads,
            Some(under) => match self.job(&under.job).is_some_and(|j| j.swarm.is_some()) {
                true => agents::Team::Swarm {
                    id: under.job.clone(),
                    name: job.title.clone(),
                },
                false => agents::Team::Alone,
            },
        }
    }

    fn start_under(
        &mut self,
        parent: &str,
        name: &str,
        (label, prompt): (String, String),
        provider: Provider,
        reads: bool,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let engine = self.engine_in(&self.picks_of(Some(parent)), provider);
        let head = self.job(parent)?;
        let mut job = Job::new(name);
        (job.title, job.named) = (name.into(), true);
        job.folder = Some(self.folder_of(head));
        job.under = Some(Under {
            job: parent.into(),
            turn: head.turns.len().saturating_sub(1),
        });
        job.turns.push(Turn {
            prompt,
            label: Some(label),
            notes: Vec::new(),
            answers: vec![Answer {
                reads,
                ..Answer::running(provider, engine)
            }],
        });
        let id = job.id.clone();
        self.jobs.push(job);
        self.save_job(&id, cx);
        self.start_turn(&id, 0, cx);
        Some(id)
    }

    pub(super) fn errand_arrived(&mut self, sent: Sent, cx: &mut Context<Self>) {
        let Sent { errand, reply } = sent;
        let parent = self
            .job(&errand.job)
            .filter(|job| job.is_running() && job.under.is_none() && job.swarm.is_none());
        let known = |name: &str| Provider::ALL.into_iter().find(|p| p.name() == name);
        let own = known(&errand.agent);
        let (Some(parent), Some(own)) = (parent.map(|job| job.id.clone()), own) else {
            reply.send(to_model::SUB_AGENTS_NOT_HERE.into()).ok();
            return;
        };
        if self.working_under(&parent).len() + errand.tasks.len() > SUB_AGENTS {
            reply.send(to_model::SUB_AGENTS_MANY.into()).ok();
            return;
        }
        let mut agents = Vec::new();
        for task in errand.tasks {
            let wanted = task.agent.as_deref().and_then(known);
            let agent = wanted.filter(|p| self.has_agent(*p)).unwrap_or(own);
            let name = match task.name.trim() {
                "" => agent.name(),
                name => name,
            };
            let said = (task.text.clone(), to_model::sub_agent(&task.text));
            agents.extend(self.start_under(&parent, name, said, agent, errand.reads, cx));
        }
        self.away.push(Away {
            parent,
            agents,
            reply: Some(reply),
        });
        cx.notify();
    }

    /// Called whenever an agent that works for another chat comes to rest.
    pub(super) fn agent_rests(&mut self, id: &str, cx: &mut Context<Self>) {
        let parent = self.head_of(id);
        if let Some(job) = self.job_mut(id) {
            job.updated_at = now_millis();
        }
        if self.job(&parent).is_some_and(|job| job.swarm.is_some()) {
            let done = self.job(id).and_then(|job| job.turns.last());
            let done =
                done.is_some_and(|t| t.answers.iter().all(|a| a.status == AnswerStatus::Done));
            if !done {
                let lines = self.board(&parent).all().len();
                self.boards.rests.insert(id.into(), lines);
            }
            self.tend_swarm(&parent, cx);
            return;
        }
        let mut told = Vec::new();
        for (ix, away) in self.away.iter().enumerate() {
            let agents = away.agents.iter().filter_map(|id| self.job(id));
            if away.parent == parent && agents.clone().all(|job| !job.is_running()) {
                let answers = agents.map(|job| to_model::sub_agent_answer(&job.title, &said(job)));
                told.push((ix, answers.collect::<Vec<_>>().join("\n\n")));
            }
        }
        for (ix, answers) in told.into_iter().rev() {
            if let Some(reply) = self.away.remove(ix).reply {
                reply.send(answers).ok();
            }
        }
        cx.notify();
    }

    pub(super) fn stop_under(&mut self, id: &str, by: &str, cx: &mut Context<Self>) {
        for agent in self.working_under(id) {
            self.stop_job(&agent, by, cx);
        }
    }

    fn board(&self, swarm: &str) -> Board {
        Board::of(self.backend.store.root(), swarm)
    }

    pub fn crew(&self) -> Option<Crew> {
        self.crew.filter(|_| self.may_start_swarm())
    }

    /// An agent at work in the chat would write into the same folder.
    fn may_start_swarm(&self) -> bool {
        self.selected_job().is_none_or(|job| {
            let idle = !job.is_running() && job.trashed_at.is_none();
            idle && job.swarm.is_none() && job.under.is_none()
        })
    }

    pub fn toggle_crew(&mut self, cx: &mut Context<Self>) {
        self.crew = match self.crew {
            Some(_) => None,
            None => {
                let here = Provider::ALL.map(|p| self.has_agent(p));
                let many = here.iter().filter(|has| **has).count();
                let each = if many > 1 { 1 } else { 3 };
                Some(Crew {
                    counts: here.map(|has| if has { each } else { 0 }),
                    minutes: 60,
                })
            }
        };
        cx.notify();
    }

    pub fn change_crew(&mut self, ix: usize, by: isize, cx: &mut Context<Self>) {
        if let Some(crew) = &mut self.crew
            && (if by < 0 {
                crew.size() > LEAST
            } else {
                crew.size() < MOST
            })
        {
            crew.counts[ix] = crew.counts[ix].saturating_add_signed(by);
        }
        cx.notify();
    }

    fn change_minutes(&mut self, by: i64, cx: &mut Context<Self>) {
        if let Some(crew) = &mut self.crew {
            let minutes = crew.minutes.saturating_add_signed(by);
            crew.minutes = minutes.clamp(SHORTEST, LONGEST);
        }
        cx.notify();
    }

    pub fn start_swarm(
        &mut self,
        goal: String,
        crew: Crew,
        from: Option<String>,
        cx: &mut Context<Self>,
    ) -> bool {
        if crew.size() < 2 {
            self.show_notice(to_user::SWARM_NEEDS_TWO, cx);
            return false;
        }
        let mut names = Vec::new();
        for (provider, count) in Provider::ALL.into_iter().zip(crew.counts) {
            names.extend((1..=count).map(|nth| (provider, format!("{} {nth}", provider.name()))));
        }
        let mut job = Job::new(&goal);
        job.picks = Some(self.picks_of(from.as_deref()));
        let from = from.and_then(|id| self.job(&id));
        job.folder = match from {
            Some(from) => Some(self.folder_of(from)),
            None => self.new_folder.clone(),
        };
        let from = from.map(|from| Under {
            job: from.id.clone(),
            turn: from.turns.len().saturating_sub(1),
        });
        job.swarm = Some(Swarm {
            goal: goal.clone(),
            minutes: crew.minutes,
            ends_at: now_millis() + crew.minutes * MINUTE,
            from: from.clone(),
        });
        job.busy = true;
        let id = job.id.clone();
        self.notice = None;
        self.jobs.insert(0, job);
        self.add_to_shelf(&id, cx);
        if let Some(from) = from {
            let project = self.project_of(&from.job);
            if let Some(project) = project.filter(|p| self.project_of(&id).as_ref() != Some(p)) {
                self.shelf.move_job(&id, &project);
                self.save_shelf(cx);
            }
            if let Some(job) = self.job_mut(&from.job) {
                job.draft.clear();
            }
            self.save_job(&from.job, cx);
        }
        self.new_in = None;
        self.show_place(&id, cx);
        self.has_looked(&id);
        self.selected = Some(id.clone());
        self.crew = None;
        self.save_job(&id, cx);
        for (provider, name) in &names {
            let others = names.iter().map(|(_, name)| name.as_str());
            let others: Vec<_> = others.filter(|other| other != name).collect();
            let told = self.goal_told(&id);
            let prompt = to_model::swarm(&told, name, &others.join(", "), crew.minutes);
            self.join_swarm(&id, name, (goal.clone(), prompt), *provider, cx);
        }
        self.tend_swarm(&id, cx);
        true
    }

    /// The goal, with the chat it came from.
    fn goal_told(&self, id: &str) -> String {
        let Some(swarm) = self.job(id).and_then(|job| job.swarm.as_ref()) else {
            return String::new();
        };
        let from = swarm.from.as_ref().and_then(|from| self.job(&from.job));
        match from.map(Job::whole_story).filter(|story| !story.is_empty()) {
            Some(story) => to_model::goal_from_chat(&swarm.goal, &story),
            None => swarm.goal.clone(),
        }
    }

    /// The chat a swarm was started from hears how it went with its next message.
    fn report_to_chat(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(swarm) = self.job(id).and_then(|job| job.swarm.clone()) else {
            return;
        };
        let Some(from) = swarm.from else {
            return;
        };
        let team = self.team_of(id).into_iter();
        let reports = team.map(|job| to_model::sub_agent_answer(&job.title, &said(job)));
        let reports = reports.collect::<Vec<_>>().join("\n\n");
        if let Some(job) = self.job_mut(&from.job) {
            job.untold
                .push(to_model::swarm_ended(&swarm.goal, &reports));
            self.save_job(&from.job, cx);
        }
    }

    fn swarms_of(&self, key: &AnswerKey) -> Vec<(&Job, &str)> {
        let jobs = self.jobs.iter().filter(|job| job.trashed_at.is_none());
        let swarms = jobs.filter_map(|job| {
            let swarm = job.swarm.as_ref()?;
            let from = swarm.from.as_ref()?;
            (from.job == key.0 && from.turn == key.1).then_some((job, swarm.goal.as_str()))
        });
        swarms.collect()
    }

    /// Swarms started from this turn that no suggestion in it shows.
    pub(super) fn swarms_from(
        &self,
        key: &AnswerKey,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let swarms = self.swarms_of(key);
        if key.2 > 0 || swarms.is_empty() {
            return None;
        }
        let answers = &self.job(&key.0)?.turns.get(key.1)?.answers;
        let steps = answers.iter().flat_map(|answer| &answer.steps);
        let suggested: Vec<_> = steps.filter_map(suggestion).map(|s| s.goal).collect();
        let others = swarms.into_iter();
        let others = others.filter(|(_, goal)| !suggested.iter().any(|known| known == goal));
        let rows: Vec<_> = others
            .map(|(job, goal)| self.swarm_row(job, goal, cx))
            .collect();
        (!rows.is_empty()).then(|| {
            let list = team_box(to_user::SWARM_STARTED, cx);
            list.children(rows).into_any_element()
        })
    }

    fn swarm_row(&self, job: &Job, goal: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = job.id.clone();
        h_flex()
            .id(SharedString::from(format!("swarm-of-{id}")))
            .debug_selector(|| "swarm-from-here".into())
            .role(Role::Button)
            .aria_label(to_user::OPEN_SWARM)
            .w_full()
            .h(px(32.))
            .px_2()
            .gap_2()
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .hover(|this| this.bg(cx.theme().foreground.opacity(0.06)))
            .child(Icon::new(Lucide::Network).small())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(cx.theme().foreground)
                    .child(goal.lines().next().unwrap_or_default().to_string()),
            )
            .child(match job.busy {
                true => to_user::WORKING,
                false => to_user::FINISHED,
            })
            .child(Icon::new(IconName::ChevronRight).xsmall())
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.select(Some(id.clone()), window, cx)
            }))
    }

    /// What the user starts with one click when an agent suggests a swarm.
    pub(super) fn suggestion_view(
        &self,
        key: &AnswerKey,
        step: &Step,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Suggestion { goal, crew } = suggestion(step)?;
        let known = self.swarms_of(key);
        let started = known.iter().find(|(_, known)| *known == goal);
        let started = started.map(|(job, _)| job.id.clone());
        let here = Provider::ALL.map(|provider| self.has_agent(provider));
        let crew = crew.fit(here);
        let counts = Provider::ALL.into_iter().zip(crew.counts);
        let counts = counts
            .filter(|(_, count)| *count > 0)
            .map(|(provider, count)| {
                h_flex()
                    .gap_1p5()
                    .child(dot(provider_color(provider)))
                    .child(format!("{} {count}", provider.name()))
            });
        let counts: Vec<_> = counts.collect();
        let from = key.0.clone();
        let running = self.job(&key.0).is_some_and(Job::is_running);
        let button = match started {
            Some(id) => Button::new("open-swarm")
                .outline()
                .small()
                .label(to_user::OPEN_SWARM)
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.select(Some(id.clone()), window, cx)
                })),
            None => Button::new("start-suggested")
                .primary()
                .small()
                .label(to_user::START_SWARM)
                .disabled(running || step.failed)
                .on_click(cx.listener({
                    let goal = goal.clone();
                    move |this, _, window, cx| {
                        cx.stop_propagation();
                        if this.start_swarm(goal.clone(), crew, Some(from.clone()), cx) {
                            let swarm = this.selected.clone();
                            this.select(swarm, window, cx);
                        }
                    }
                })),
        };
        let card = team_box(to_user::SWARM_SUGGESTION, cx)
            .child(
                div()
                    .px_2()
                    .text_color(cx.theme().foreground)
                    .child(words(format!("goal-{}-{}", key.0, step.at), goal)),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .px_2()
                    .pt_2()
                    .pb_1()
                    .gap_4()
                    .children(counts)
                    .child(to_user::minutes(crew.minutes))
                    .child(
                        div()
                            .ml_auto()
                            .debug_selector(|| "start-suggested".into())
                            .child(button),
                    ),
            );
        Some(card.into_any_element())
    }

    fn join_swarm(
        &mut self,
        swarm: &str,
        name: &str,
        said: (String, String),
        provider: Provider,
        cx: &mut Context<Self>,
    ) {
        if let Some(agent) = self.start_under(swarm, name, said, provider, false, cx) {
            self.boards.rests.insert(agent, 0);
        }
    }

    pub fn add_to_swarm(&mut self, id: &str, provider: Provider, cx: &mut Context<Self>) {
        if !self.has_agent(provider) {
            return self.show_notice(to_user::agent_missing_now(provider), cx);
        }
        let team = self.team_of(id);
        if team.len() >= MOST {
            return self.show_notice(to_user::SWARM_IS_FULL, cx);
        }
        let others: Vec<_> = team.iter().map(|job| job.title.clone()).collect();
        let name = (1..).map(|nth| format!("{} {nth}", provider.name()));
        let name = name.into_iter().find(|name| !others.contains(name));
        let (Some(name), Some(swarm)) = (name, self.lengthen_if_over(id, cx)) else {
            return;
        };
        let left = swarm.ends_at.saturating_sub(now_millis()).div_ceil(MINUTE);
        let prompt = to_model::swarm(&self.goal_told(id), &name, &others.join(", "), left);
        self.tell_board(id, &to_user::joined(&name), cx);
        self.join_swarm(id, &name, (swarm.goal, prompt), provider, cx);
        self.tend_swarm(id, cx);
    }

    fn lengthen_if_over(&mut self, id: &str, cx: &mut Context<Self>) -> Option<Swarm> {
        let now = now_millis();
        let swarm = self.job_mut(id)?.swarm.as_mut()?;
        if swarm.ends_at <= now {
            swarm.ends_at = now + swarm.minutes * MINUTE;
        }
        let swarm = swarm.clone();
        self.save_job(id, cx);
        Some(swarm)
    }

    pub fn give_time(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(swarm) = self.job_mut(id).and_then(|job| job.swarm.as_mut()) {
            swarm.ends_at = swarm.ends_at.max(now_millis()) + MORE_TIME * MINUTE;
        }
        self.save_job(id, cx);
        cx.notify();
    }

    fn tell_board(&mut self, id: &str, text: &str, cx: &mut Context<Self>) {
        let post = Post {
            from: MASA.into(),
            text: text.into(),
            ..Post::default()
        };
        if let Err(error) = self.board(id).post(post) {
            self.show_notice(format!("{error:#}"), cx);
        }
    }

    pub fn write_on_board(&mut self, id: &str, text: String, cx: &mut Context<Self>) -> bool {
        let to = self.writes_to.clone();
        let seen = self.boards.seen.get(id).map(|seen| seen.1.as_slice());
        let open = board::open_questions(seen.unwrap_or_default());
        let only = match open.as_slice() {
            [one] if to.as_ref().is_none_or(|to| *to == one.from) => Some(one.no),
            _ => None,
        };
        let post = Post {
            from: USER.into(),
            to: to.clone(),
            answers: self.answers_post.take().or(only),
            text: text.clone(),
            ..Post::default()
        };
        let no = match self.board(id).post(post) {
            Ok(no) => no,
            Err(error) => {
                self.show_notice(format!("{error:#}"), cx);
                return false;
            }
        };
        self.notice = None;
        self.writes_to = None;
        self.lengthen_if_over(id, cx);
        let team = self.team_of(id).into_iter();
        let heard: Vec<String> = team
            .filter(|job| to.as_ref().is_none_or(|to| *to == job.title))
            .filter(|job| job.is_running() && !reads_board(job) && self.is_heard(&job.id))
            .map(|job| job.id.clone())
            .collect();
        for (_, running) in self
            .running
            .iter()
            .filter(|(key, _)| heard.contains(&key.0))
        {
            let told = to_model::user_posted(no, &text);
            running.asides.try_send(told).ok();
        }
        self.board_scroll.scroll_to_bottom();
        self.tend_swarm(id, cx);
        true
    }

    pub(super) fn tend_swarms(&mut self, cx: &mut Context<Self>) -> bool {
        let swarms = self.jobs.iter().filter(|job| job.swarm.is_some());
        let swarms = swarms.filter(|job| job.trashed_at.is_none() && !job.archived);
        let swarms: Vec<_> = swarms.map(|job| job.id.clone()).collect();
        swarms.iter().for_each(|id| self.tend_swarm(id, cx));
        self.jobs.iter().any(|job| job.busy)
    }

    pub(super) fn tend_swarm(&mut self, id: &str, cx: &mut Context<Self>) {
        let board = self.board(id);
        let size = board.size();
        if self.boards.seen.get(id).is_none_or(|seen| seen.0 != size) {
            let entries = board.all();
            let old = self.boards.seen.get(id).map(|seen| &seen.1);
            let open = board::open_questions(&entries);
            let known = old.map(|old| board::open_questions(old).len());
            let asked = open
                .last()
                .filter(|_| known.is_some_and(|known| known < open.len()));
            let asked = asked.map(|post| to_user::swarm_asks(&post.from, &post.text));
            let scroll = &self.board_scroll;
            let left = scroll.max_offset().y + scroll.offset().y;
            if left < px(80.) {
                scroll.scroll_to_bottom();
            }
            self.boards.seen.insert(id.into(), (size, entries));
            if let Some(text) = asked {
                self.notify_user(Some(id), &text, cx);
            }
            cx.notify();
        }
        let Some(job) = self.job(id) else {
            return;
        };
        let (was_busy, ends_at) = (job.busy, job.swarm.as_ref().map_or(0, |s| s.ends_at));
        if now_millis() >= ends_at {
            if !self.working_under(id).is_empty() {
                self.tell_board(id, to_user::SWARM_TIME_IS_UP, cx);
                // Stopping brings us back here with nobody at work.
                return self.stop_under(id, to_user::SWARM_TIME_IS_UP, cx);
            }
        } else {
            self.call_back(id, cx);
        }
        let busy = !self.working_under(id).is_empty();
        let entries = self.boards.seen.get(id).map(|seen| &seen.1);
        let asks = busy && entries.is_some_and(|e| !board::open_questions(e).is_empty());
        let asks = asks || self.is_asked(id);
        let Some(job) = self.job_mut(id) else {
            return;
        };
        let asked_before = std::mem::replace(&mut job.asking, asks);
        job.busy = busy;
        if was_busy && !busy {
            job.unread = true;
            job.updated_at = now_millis();
            let text = to_user::job_finished(&job.title);
            self.notify_user(Some(id), &text, cx);
            self.add_toast(id, cx);
            self.show_happy(cx);
            self.save_job(id, cx);
            self.report_to_chat(id, cx);
            if self.is_shown(id) {
                self.mark_seen(cx);
            }
        } else if asks && !asked_before {
            self.add_toast(id, cx);
        }
        if was_busy || busy {
            cx.notify();
        }
    }

    /// Wakes agents that came to rest and are written to.
    fn call_back(&mut self, id: &str, cx: &mut Context<Self>) {
        let board = self.board(id);
        let Some(lines) = self.boards.seen.get(id).map(|seen| seen.1.clone()) else {
            return;
        };
        let team = self.team_of(id).into_iter();
        let resting = team.filter(|job| !job.is_running());
        let resting: Vec<_> = resting.map(|j| (j.id.clone(), j.title.clone())).collect();
        for (agent, name) in resting {
            let from = *self
                .boards
                .rests
                .entry(agent.clone())
                .or_insert(lines.len());
            let unread = board.unread(&name);
            let new = board::posts(&lines[from.min(lines.len())..]);
            let mut new = new.filter(|post| {
                let to_me = post.to.as_ref() == Some(&name);
                let to_all = post.from == USER && post.to.is_none();
                (to_me || to_all) && board::posts(&unread).any(|u| u.no == post.no)
            });
            let Some(first) = new.next() else {
                continue;
            };
            let by_user = first.from == USER || new.any(|post| post.from == USER);
            let calls = self.boards.calls.entry(agent.clone()).or_default();
            if by_user {
                *calls = 0;
            } else if *calls >= CALLS {
                continue;
            }
            *calls += 1;
            self.boards.rests.insert(agent.clone(), lines.len());
            let step = Step::said(0, to_user::CALLED_BACK.into());
            self.go_on(&agent, None, vec![step], to_model::BOARD_CALLS.into(), cx);
        }
    }

    /// The agents a step started, in its place in the answer.
    pub(super) fn sub_agents_view(
        &self,
        key: &AnswerKey,
        step: &Step,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let names = to_user::names_of_sub_agents(&step.what)?;
        let names: Vec<_> = names.split(", ").collect();
        self.sub_agents_list(key, |name| names.contains(&name), cx)
    }

    /// The agents no step of the turn names.
    pub(super) fn other_sub_agents(
        &self,
        key: &AnswerKey,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if key.2 > 0 {
            return None;
        }
        let answers = &self.job(&key.0)?.turns.get(key.1)?.answers;
        let steps = answers.iter().flat_map(|answer| &answer.steps);
        let named = steps.filter_map(|step| to_user::names_of_sub_agents(&step.what));
        let named: Vec<_> = named.flat_map(|names| names.split(", ")).collect();
        self.sub_agents_list(key, |name| !named.contains(&name), cx)
    }

    fn sub_agents_list(
        &self,
        key: &AnswerKey,
        shows: impl Fn(&str) -> bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let team = self.team_of(&key.0).into_iter();
        let team = team.filter(|j| j.under.as_ref().is_some_and(|u| u.turn == key.1));
        let team = team.filter(|j| shows(&j.title));
        let rows: Vec<_> = team.map(|job| self.sub_agent_row(job, cx)).collect();
        if rows.is_empty() {
            return None;
        }
        let list = team_box(to_user::SUB_AGENTS, cx)
            .debug_selector(|| "sub-agents".into())
            .children(rows);
        Some(list.into_any_element())
    }

    fn sub_agent_row(&self, job: &Job, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = job.id.clone();
        h_flex()
            .id(SharedString::from(format!("sub-{id}")))
            .debug_selector(|| "sub-agent".into())
            .role(Role::Button)
            .aria_label(job.title.clone())
            .w_full()
            .h(px(32.))
            .px_2()
            .gap_2()
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .hover(|this| this.bg(cx.theme().foreground.opacity(0.06)))
            .child(mark(job, cx))
            .child(
                div()
                    .w(px(168.))
                    .flex_shrink_0()
                    .truncate()
                    .text_color(cx.theme().foreground)
                    .child(job.title.clone()),
            )
            .child(div().flex_1().min_w_0().truncate().child(state(job)))
            .child(Icon::new(IconName::ChevronRight).xsmall())
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.select(Some(id.clone()), window, cx)
            }))
    }

    /// Leads back from the chat of an agent to the chat or swarm it works for.
    pub(super) fn back_to_head(&self, cx: &mut Context<Self>) -> Option<Button> {
        let job = self.selected_job()?;
        let from = job.swarm.as_ref().and_then(|swarm| swarm.from.as_ref());
        let under = job.under.as_ref().or(from)?;
        let head = self.job(&under.job)?;
        let id = head.id.clone();
        let back = Button::new("back-to-head")
            .ghost()
            .small()
            .icon(Lucide::ArrowLeft)
            .child(div().max_w(px(320.)).truncate().child(head.title.clone()))
            .on_click(
                cx.listener(move |this, _, window, cx| this.select(Some(id.clone()), window, cx)),
            );
        Some(back)
    }

    pub(super) fn crew_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.may_start_swarm() {
            return None;
        }
        let button = Button::new("swarm")
            .ghost()
            .small()
            .icon(Lucide::Network)
            .child(to_user::SWARM)
            .selected(self.crew.is_some())
            .tooltip(to_user::SWARM_TIP)
            .on_click(cx.listener(|this, _, _, cx| this.toggle_crew(cx)));
        let button = div().debug_selector(|| "swarm".into()).child(button);
        Some(button.into_any_element())
    }

    pub(super) fn crew_view(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let crew = self.crew()?;
        let size = crew.size();
        let mut cells = Vec::new();
        for (ix, provider) in Provider::ALL.into_iter().enumerate() {
            if !self.has_agent(provider) {
                continue;
            }
            let (name, count) = (provider.name(), crew.counts[ix]);
            let less = stepper(name, false, count > 0 && size > LEAST, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.change_crew(ix, -1, cx)));
            let more = stepper(name, true, size < MOST, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.change_crew(ix, 1, cx)));
            let mark = dot(provider_color(provider)).into_any_element();
            cells.push(cell(mark, name, count.to_string(), less, more, cx));
        }
        let (by, name) = (SHORTEST as i64, to_user::SWARM_TIME);
        let less = stepper(name, false, crew.minutes > SHORTEST, cx)
            .on_click(cx.listener(move |this, _, _, cx| this.change_minutes(-by, cx)));
        let more = stepper(name, true, crew.minutes < LONGEST, cx)
            .on_click(cx.listener(move |this, _, _, cx| this.change_minutes(by, cx)));
        let mark = Icon::new(Lucide::Clock).xsmall().into_any_element();
        let minutes = to_user::minutes(crew.minutes);
        cells.push(cell(mark, name, minutes, less, more, cx));
        let row = h_flex()
            .debug_selector(|| "crew".into())
            .w_full()
            .flex_wrap()
            .gap_2()
            .text_sm()
            .children(cells);
        Some(row.into_any_element())
    }

    /// Who on the board the message goes to.
    pub(super) fn board_target(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let job = self.selected_job().filter(|job| job.swarm.is_some())?;
        let muted = cx.theme().muted_foreground;
        if let Some(no) = self.answers_post {
            let entries = self.boards.seen.get(&job.id).map(|seen| &seen.1)?;
            let post = board::posts(entries).find(|post| post.no == no)?;
            let row = h_flex()
                .gap_2()
                .text_sm()
                .text_color(muted)
                .child(Icon::new(Lucide::Reply).small())
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(to_user::answering(&post.from, &post.text)),
                )
                .child(
                    Button::new("not-answering")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .tooltip(to_user::CANCEL)
                        .on_click(cx.listener(|this, _, _, cx| {
                            (this.answers_post, this.writes_to) = (None, None);
                            cx.notify();
                        })),
                );
            return Some(row.into_any_element());
        }
        let team = self.team_of(&job.id).into_iter();
        let names = team.map(|job| Some(job.title.clone()));
        let chips = std::iter::once(None).chain(names).map(|name| {
            let on = self.writes_to == name;
            let label = name.clone().unwrap_or_else(|| to_user::EVERYONE.into());
            h_flex()
                .id(SharedString::from(format!("to-{label}")))
                .role(Role::Button)
                .h(px(22.))
                .px_2()
                .rounded(cx.theme().radius)
                .cursor_pointer()
                .hover(|this| this.bg(cx.theme().foreground.opacity(0.08)))
                .when(on, |this| this.bg(cx.theme().foreground.opacity(0.14)))
                .when(!on, |this| this.text_color(muted))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.writes_to = name.clone();
                    cx.notify();
                }))
        });
        let row = h_flex()
            .flex_wrap()
            .gap_1()
            .text_xs()
            .child(div().pr_1().text_color(muted).child(to_user::WRITES_TO))
            .children(chips.collect::<Vec<_>>());
        Some(row.into_any_element())
    }

    pub(super) fn swarm_desk(&self, job: &Job, cx: &mut Context<Self>) -> Option<AnyElement> {
        let swarm = job.swarm.as_ref()?;
        let muted = cx.theme().muted_foreground;
        let entries = self.boards.seen.get(&job.id).map(|seen| seen.1.as_slice());
        let entries = entries.unwrap_or_default();
        let left = swarm.ends_at.saturating_sub(now_millis()).div_ceil(MINUTE);
        let time = match (job.busy, left) {
            (false, _) => to_user::SWARM_RESTS.to_string(),
            (true, left) => to_user::minutes_left(left),
        };
        let id = job.id.clone();
        let more = Button::new("more-time")
            .outline()
            .xsmall()
            .label(to_user::more_minutes(MORE_TIME))
            .on_click(cx.listener(move |this, _, _, cx| this.give_time(&id, cx)));
        let goal = attach::split(&swarm.goal).0.to_string();
        let head = h_flex()
            .w_full()
            .flex_shrink_0()
            .gap_4()
            .items_start()
            .child(
                div()
                    .id("swarm-goal")
                    .flex_1()
                    .min_w_0()
                    .max_h(px(96.))
                    .overflow_y_scroll()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(words("swarm-goal-words".into(), goal)),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap_2()
                    .h(px(28.))
                    .text_sm()
                    .text_color(muted)
                    .child(time)
                    .when(job.busy, |this| this.child(more)),
            );
        let side = v_flex()
            .id("swarm-side")
            .w(px(SIDE))
            .ml(px(-8.))
            .flex_shrink_0()
            .h_full()
            .gap_5()
            .overflow_y_scroll()
            .child(self.swarm_agents(job, cx))
            .children(works_view(&board::works(entries), cx));
        let narrow = self.wide < halves::NARROW;
        let side = side.when(narrow, |this| this.w_full().h_auto().max_h(relative(0.4)));
        let body = div()
            .flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .gap_5()
            .items_start()
            .when(narrow, |this| this.flex_col())
            .child(side)
            .child(self.board_view(job, entries, cx));
        let desk = v_flex()
            .debug_selector(|| "swarm-desk".into())
            .flex_1()
            .min_h_0()
            .w_full()
            .max_w(px(868.))
            .mx_auto()
            .px_6()
            .pt_2()
            .gap_5()
            .child(head)
            .child(body);
        Some(desk.into_any_element())
    }

    fn swarm_agents(&self, swarm: &Job, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let team: Vec<_> = self.team_of(&swarm.id).into_iter().cloned().collect();
        let full = team.len() >= MOST;
        let rows =
            team.iter().map(|job| {
                let (id, stops) = (job.id.clone(), job.id.clone());
                h_flex()
                    .id(SharedString::from(format!("agent-{id}")))
                    .debug_selector(|| "swarm-agent".into())
                    .role(Role::Button)
                    .aria_label(job.title.clone())
                    .w_full()
                    .px_2()
                    .py_1p5()
                    .gap_2()
                    .rounded(cx.theme().radius)
                    .cursor_pointer()
                    .hover(|this| this.bg(cx.theme().foreground.opacity(0.06)))
                    .child(mark(job, cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(job.title.clone()))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .truncate()
                                    .child(state(job)),
                            ),
                    )
                    .when(job.is_running(), |this| {
                        let stop = Button::new("stop-one")
                            .ghost()
                            .xsmall()
                            .icon(Lucide::CircleStop)
                            .tooltip(to_user::STOP)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.stop_job(&stops, to_user::STOP, cx)
                            }));
                        this.child(stop)
                    })
                    .child(Icon::new(IconName::ChevronRight).xsmall().text_color(muted))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select(Some(id.clone()), window, cx)
                    }))
            });
        let rows: Vec<_> = rows.collect();
        let here: Vec<_> = Provider::ALL
            .into_iter()
            .filter(|p| self.has_agent(*p))
            .collect();
        let (masa, id) = (cx.entity(), swarm.id.clone());
        let add = Button::new("add-agent")
            .ghost()
            .small()
            .icon(IconName::Plus)
            .label(to_user::ADD_AGENT)
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                here.iter().fold(menu, |menu, provider| {
                    let (masa, id, provider) = (masa.clone(), id.clone(), *provider);
                    let item = PopupMenuItem::new(provider.name());
                    menu.item(item.on_click(move |_, _, cx| {
                        masa.update(cx, |this, cx| this.add_to_swarm(&id, provider, cx))
                    }))
                })
            });
        v_flex()
            .w_full()
            .gap_0p5()
            .child(heading(to_user::AGENTS, cx))
            .children(rows)
            .when(!full, |this| this.child(h_flex().child(add)))
    }

    fn board_view(
        &self,
        job: &Job,
        entries: &[Entry],
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = board::open_questions(entries);
        let open: Vec<u64> = open.iter().map(|post| post.no).collect();
        let team: Vec<_> = self.team_of(&job.id).into_iter().collect();
        let color = |name: &str| {
            let agent = team.iter().find(|job| job.title == name);
            let answer = agent.and_then(|job| job.turns.first()?.answers.first());
            answer.map_or(cx.theme().foreground, |a| provider_color(a.provider))
        };
        let posts: Vec<_> = board::posts(entries)
            .map(|post| {
                let quoted = post.answers.and_then(|no| {
                    let asked = board::posts(entries).find(|p| p.no == no)?;
                    Some(to_user::quoted(&asked.from, &asked.text))
                });
                (post.clone(), color(&post.from), quoted)
            })
            .collect();
        let empty = posts.is_empty();
        let posts: Vec<_> = posts
            .into_iter()
            .map(|(post, color, quoted)| {
                let waits = open.contains(&post.no);
                self.post_view(post, color, quoted, waits, cx)
            })
            .collect();
        let narrow = self.wide < halves::NARROW;
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .map(|this| match narrow {
                true => this.w_full().ml(px(-8.)),
                false => this.h_full(),
            })
            .gap_1()
            .child(heading(to_user::BOARD, cx))
            .child(
                div()
                    .id("board")
                    .debug_selector(|| "board".into())
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.board_scroll)
                    .child(
                        v_flex()
                            .w_full()
                            .gap_5()
                            .pb_4()
                            .pr_3()
                            .children(posts)
                            .when(empty, |this| {
                                let text = match job.busy {
                                    true => to_user::BOARD_STARTS,
                                    false => to_user::BOARD_EMPTY,
                                };
                                this.text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(text)
                            }),
                    ),
            )
    }

    fn post_view(
        &self,
        post: Post,
        color: Hsla,
        quoted: Option<String>,
        waits: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let muted = cx.theme().muted_foreground;
        let (no, from) = (post.no, post.from.clone());
        let by_user = post.from == USER;
        let to = post.to.map(|to| {
            h_flex()
                .gap_1()
                .text_color(muted)
                .child(Icon::new(Lucide::ArrowRight).xsmall())
                .child(if to == USER {
                    to_user::TO_YOU.into()
                } else {
                    to
                })
        });
        let line = h_flex()
            .gap_2()
            .text_sm()
            .when(!by_user && post.from != MASA, |this| this.child(dot(color)))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(if by_user {
                to_user::YOU.into()
            } else {
                post.from
            }))
            .children(to)
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(to_user::ago(now_millis().saturating_sub(post.at))),
            )
            .when(waits, |this| {
                let text = div().text_xs().text_color(cx.theme().warning);
                this.child(text.child(to_user::WAITS_FOR_YOU))
            });
        let text = attach::split(&post.text).0.to_string();
        v_flex()
            .w_full()
            .gap_1()
            .px_2()
            .when(by_user, |this| {
                this.py_2()
                    .rounded(cx.theme().radius * 1.5)
                    .bg(cx.theme().foreground.opacity(0.07))
            })
            .child(line)
            .children(quoted.map(|text| div().text_xs().text_color(muted).truncate().child(text)))
            .child(words(format!("post-{no}"), text))
            .when(waits, |this| {
                let answer = Button::new(("answer-post", no))
                    .primary()
                    .small()
                    .label(to_user::ANSWER)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        (this.answers_post, this.writes_to) = (Some(no), Some(from.clone()));
                        this.composer
                            .update(cx, |state, cx| state.focus(window, cx));
                        cx.notify();
                    }));
                this.child(h_flex().pt_1().child(answer))
            })
    }

    pub fn board_posts(&self, id: &str) -> Vec<Post> {
        let entries = self.boards.seen.get(id).map(|seen| seen.1.as_slice());
        board::posts(entries.unwrap_or_default()).cloned().collect()
    }
}

fn reads_board(job: &Job) -> bool {
    let step = job.working().and_then(|answer| answer.steps.last());
    step.is_some_and(|step| step.running && step.tool == Some(Tool::Board))
}

/// What a sub-agent reports to the agent that started it.
fn said(job: &Job) -> String {
    let answer = job.turns.last().and_then(|turn| turn.answers.last());
    let Some(answer) = answer else {
        return String::new();
    };
    let last = answer.last_words().trim();
    match answer.status == AnswerStatus::Done && !last.is_empty() {
        true => last.into(),
        false => answer.told(),
    }
}

fn mark(job: &Job, cx: &App) -> AnyElement {
    let answer = job.turns.last().and_then(|turn| turn.answers.last());
    let Some(answer) = answer else {
        return div().into_any_element();
    };
    let color = provider_color(answer.provider);
    match answer.status {
        AnswerStatus::Running => {
            breathing_dot(SharedString::from(format!("at-work-{}", job.id)), color)
                .into_any_element()
        }
        AnswerStatus::Failed => dot(cx.theme().danger).into_any_element(),
        _ => dot(color.opacity(0.45)).into_any_element(),
    }
}

fn state(job: &Job) -> String {
    let answer = job.turns.last().and_then(|turn| turn.answers.last());
    match answer.map(|answer| answer.status) {
        Some(AnswerStatus::Running) => view::doing(job),
        Some(AnswerStatus::Failed) => {
            let error = answer.and_then(|a| a.error.clone());
            error.unwrap_or_else(|| to_user::FAILED.into())
        }
        Some(AnswerStatus::Stopped) => to_user::STOPPED.into(),
        _ => match last_words(job).lines().next() {
            Some(line) if !line.trim().is_empty() => to_user::done_with(line),
            _ => to_user::DONE.into(),
        },
    }
}

fn stepper(name: &str, more: bool, usable: bool, cx: &App) -> Stateful<Div> {
    let (act, icon, label) = match more {
        true => ("more", Lucide::Plus, to_user::one_more(name)),
        false => ("less", Lucide::Minus, to_user::one_less(name)),
    };
    let id = format!("{act}-{name}");
    let hint = id.clone();
    h_flex()
        .id(SharedString::from(id))
        .debug_selector(move || hint)
        .role(Role::Button)
        .aria_label(label)
        .size(px(24.))
        .flex_shrink_0()
        .justify_center()
        .rounded(cx.theme().radius)
        .child(Icon::new(icon).xsmall())
        .when(!usable, |this| this.opacity(0.3))
        .when(usable, |this| {
            this.cursor_pointer()
                .hover(|this| this.bg(cx.theme().foreground.opacity(0.1)))
        })
}

fn cell(
    mark: AnyElement,
    name: &'static str,
    value: String,
    less: Stateful<Div>,
    more: Stateful<Div>,
    cx: &App,
) -> Div {
    h_flex()
        .flex_1()
        .min_w(px(184.))
        .h(px(36.))
        .pl_3()
        .pr_1p5()
        .gap_2()
        .rounded(cx.theme().radius)
        .bg(cx.theme().foreground.opacity(0.05))
        .child(mark)
        .child(div().flex_1().min_w_0().truncate().child(name))
        .child(less)
        .child(
            h_flex()
                .min_w(px(20.))
                .flex_shrink_0()
                .justify_center()
                .child(value),
        )
        .child(more)
}

fn heading(name: &'static str, cx: &App) -> Div {
    div()
        .px_2()
        .pb_1()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(name)
}

fn works_view(works: &[board::Work], cx: &App) -> Option<Div> {
    if works.is_empty() {
        return None;
    }
    let muted = cx.theme().muted_foreground;
    let rows = works.iter().map(|work| {
        let ring = || {
            h_flex()
                .size(px(14.))
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(muted)
        };
        let mark = match (work.done, &work.by) {
            (true, _) => Icon::new(IconName::CircleCheck)
                .small()
                .text_color(muted)
                .into_any_element(),
            (false, Some(_)) => ring()
                .child(div().size(px(6.)).rounded_full().bg(cx.theme().foreground))
                .into_any_element(),
            (false, None) => ring().into_any_element(),
        };
        let owner = work.by.clone().unwrap_or_else(|| to_user::NOBODY.into());
        let what = work.what.clone();
        h_flex()
            .id(SharedString::from(format!("work-{}", work.no)))
            .px_2()
            .gap_2()
            .items_start()
            .text_sm()
            .child(
                h_flex()
                    .size(px(16.))
                    .mt(px(3.))
                    .flex_shrink_0()
                    .justify_center()
                    .child(mark),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .line_clamp(2)
                            .text_ellipsis()
                            .when(work.done, |this| this.text_color(muted))
                            .child(what.clone()),
                    )
                    .child(div().text_xs().text_color(muted).child(owner)),
            )
            .tooltip(move |window, cx| Tooltip::new(what.clone()).build(window, cx))
    });
    let rows: Vec<_> = rows.collect();
    Some(
        v_flex()
            .w_full()
            .gap_2()
            .child(heading(to_user::WORKS, cx))
            .children(rows),
    )
}
