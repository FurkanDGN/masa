use super::glide::glide;
use super::scroll::{page_scrolls, scroll_box};
use super::view::{breathing_dot, dot, provider_color, stop_button, whole_name};
use super::*;
use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::Input,
        text::TextView,
        v_flex,
    },
    prelude::FluentBuilder as _,
};

const ROW: f32 = 40.;
/// The cut row at the end shows that the list goes on.
const LIST: f32 = 5.8 * ROW;
const TAB: f32 = 32.;
pub(super) const HELPER: f32 = 112.;
const SLIDE: Duration = Duration::from_millis(260);

const GROUPS: [Group; 7] = [
    Group::Waiting,
    Group::Alarms,
    Group::Running,
    Group::Watching,
    Group::Parked,
    Group::Recent,
    Group::Limits,
];

/// Where each tab was drawn, from the left end of the tabs.
pub(super) type TabPlaces = Rc<RefCell<HashMap<Group, (f32, f32)>>>;

pub(super) struct Line {
    mine: bool,
    text: String,
    view: Entity<TextViewState>,
}

impl Line {
    fn set(&mut self, text: String, cx: &mut App) {
        self.view.update(cx, |view, cx| view.set_text(&text, cx));
        self.text = text;
    }
}

#[derive(Default)]
pub(super) struct Talk {
    lines: Vec<Line>,
    session: Option<String>,
    offers: Vec<Offer>,
    task: Option<AbortHandle>,
    forgot: bool,
    pub(super) scroll: ScrollHandle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Group {
    Waiting,
    Running,
    Watching,
    Alarms,
    Parked,
    Recent,
    Limits,
}

impl Group {
    fn name(self) -> &'static str {
        match self {
            Group::Waiting => to_user::GROUP_WAITING,
            Group::Running => to_user::GROUP_RUNNING,
            Group::Watching => to_user::GROUP_WATCHING,
            Group::Alarms => to_user::GROUP_ALARMS,
            Group::Parked => to_user::GROUP_PARKED,
            Group::Recent => to_user::GROUP_RECENT,
            Group::Limits => to_user::LIMITS,
        }
    }
}

impl Workspace {
    pub fn talk_box(&self) -> &Entity<InputState> {
        &self.talk_box
    }

    pub fn talked(&self) -> Vec<(bool, &str)> {
        let lines = self.talk.lines.iter();
        lines.map(|line| (line.mine, line.text.as_str())).collect()
    }

    pub fn offers(&self) -> usize {
        self.talk.offers.len()
    }

    pub fn reminder(&self) -> Option<&str> {
        self.follow.current().map(|r| r.text.as_str())
    }

    pub(super) fn is_talking(&self) -> bool {
        self.talk.task.is_some()
    }

    pub(super) fn stop_talking(&mut self, cx: &mut Context<Self>) {
        if let Some(task) = self.talk.task.take() {
            task.abort();
            if self.talk.lines.last().is_some_and(|l| l.text.is_empty()) {
                self.talk.lines.pop();
            }
        }
        cx.notify();
    }

    pub(super) fn talk_now(&self) -> (Vec<(bool, String)>, Vec<Offer>) {
        let lines = self.talk.lines.iter().filter(|line| !line.text.is_empty());
        let lines = lines.map(|line| (line.mine, line.text.clone()));
        (lines.collect(), self.talk.offers.clone())
    }

    pub(super) fn remember_talk(
        &mut self,
        lines: Vec<(bool, String)>,
        offers: Vec<Offer>,
        cx: &mut Context<Self>,
    ) {
        self.talk.forgot = !lines.is_empty();
        let lines = lines.into_iter().map(|(mine, text)| {
            let view = cx.new(|cx| TextViewState::markdown(&text, cx));
            Line { mine, text, view }
        });
        self.talk.lines = lines.collect();
        self.talk.offers = offers;
        self.talk.scroll.scroll_to_bottom();
    }

    pub(super) fn submit_talk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.talk_box.read(cx).value().trim().to_string();
        if text.is_empty() {
            self.look_around(true, cx);
        } else if self.say_to_helper(text, window, cx) {
            self.talk_box
                .update(cx, |state, cx| state.set_value("", window, cx));
        }
    }

    pub fn say_to_helper(
        &mut self,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.is_talking() {
            return false;
        }
        let Some(provider) = self.helper_agent() else {
            self.show_notice(to_user::NO_HELPER_AGENT, cx);
            return false;
        };
        let state = follow::state(&self.jobs, &self.watches, &self.alarms, &self.limits_told());
        let shown = self.follow.current().cloned();
        let asked = shown.as_ref().map(|r| r.told()).unwrap_or_default();
        let before = match std::mem::take(&mut self.talk.forgot) {
            true => {
                let lines = self.talk.lines.iter().rev().take(8).rev();
                let lines: Vec<_> = lines
                    .map(|l| to_model::talk_line(l.mine, &l.text))
                    .collect();
                to_model::already_talked(&lines.join("\n"))
            }
            false => String::new(),
        };
        let said = text.clone();
        for (mine, text) in [(true, text.clone()), (false, String::new())] {
            let view = cx.new(|cx| TextViewState::markdown(&text, cx));
            self.talk.lines.push(Line { mine, text, view });
        }
        self.talk.offers.clear();
        self.talk.scroll.scroll_to_bottom();
        let (tx, rx) = async_channel::unbounded();
        let task = self.backend.runtime.spawn(follow::talk(
            self.backend.agents.clone(),
            provider,
            self.engine_in(&self.settings.picks, provider),
            self.talk.session.clone(),
            to_model::to_helper(&state, &format!("{before}{asked}{text}")),
            tx,
        ));
        self.talk.task = Some(task.abort_handle());
        cx.spawn_in(window, async move |this, cx| {
            let mut whole = String::new();
            let mut end = None;
            while let Ok(event) = rx.recv().await {
                match event {
                    Event::Text(more) => whole.push_str(&more),
                    Event::Session(id) => {
                        this.update(cx, |this, _| this.talk.session = Some(id)).ok();
                        continue;
                    }
                    Event::Done => end = Some(None),
                    Event::Failed(error) | Event::Limited { error, .. } => end = Some(Some(error)),
                    _ => continue,
                }
                let shown = follow::shown(&whole).to_string();
                this.update(cx, |this, cx| {
                    if this.is_talking()
                        && let Some(line) = this.talk.lines.last_mut()
                    {
                        line.set(shown, cx);
                        this.talk.scroll.scroll_to_bottom();
                        cx.notify();
                    }
                })
                .ok();
                if end.is_some() {
                    break;
                }
            }
            this.update_in(cx, |this, window, cx| {
                if this.talk.task.take().is_none() {
                    return;
                }
                let error = end.unwrap_or(Some(to_user::HELPER_SILENT.into()));
                let reply = follow::reply(&whole);
                if let Some(line) = this.talk.lines.last_mut() {
                    if let Some(error) = &error {
                        this.talk.session = None;
                        this.talk.forgot = true;
                        line.set(to_user::could_not_answer(error), cx);
                    } else if line.text.is_empty() {
                        line.set(to_user::HELPER_READY.into(), cx);
                    }
                }
                if error.is_none() {
                    if let Some(remind) = reply.remind {
                        this.follow.remind(remind);
                        this.save_follow(cx);
                    }
                    if reply.settled && shown.is_some() && this.follow.current() == shown.as_ref() {
                        this.follow.settle(&said);
                        this.save_follow(cx);
                    }
                    this.talk.offers = reply.offers;
                    if reply.now && this.selected.is_none() && !this.page_is_open() {
                        this.take_offer(0, window, cx);
                    }
                }
                this.talk.scroll.scroll_to_bottom();
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
        true
    }

    pub fn take_offer(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(offer) = self.talk.offers.get(ix).cloned() else {
            return;
        };
        let job = offer.job.filter(|id| self.job(id).is_some());
        if offer.prompt.is_empty() && job.is_none() {
            self.show_notice(to_user::JOB_IS_GONE, cx);
            return;
        }
        self.talk.offers.clear();
        self.select(job, window, cx);
        if !offer.prompt.is_empty() {
            self.start_with_one(offer.prompt, offer.label, offer.folder, cx);
        }
    }

    pub(super) fn start_with_one(
        &mut self,
        prompt: String,
        label: String,
        folder: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> bool {
        let picked = self.new_folder.clone();
        if let Some(folder) = folder.filter(|f| f.is_absolute() && f.is_dir()) {
            self.new_folder = Some(folder);
        }
        let mut ready = self.settings.picks.targets.iter().chain(&Provider::ALL);
        let target = ready.find(|p| self.has_agent(**p)).copied();
        let sent = self.send_as(prompt, Some(label), target.into_iter().collect(), cx);
        self.new_folder = picked;
        sent
    }

    pub(super) fn helper_says(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.is_talking() {
            return self.show_notice(text.to_string(), cx);
        }
        let view = cx.new(|cx| TextViewState::markdown(text, cx));
        self.talk.lines.push(Line {
            mine: false,
            text: text.into(),
            view,
        });
        self.talk.forgot = true;
        self.talk.scroll.scroll_to_bottom();
        cx.notify();
    }

    fn limits_told(&self) -> String {
        let known = Provider::ALL.into_iter().filter_map(|provider| {
            let limits = self.limits.get(&provider)?.as_ref().ok()?;
            let limits: Vec<_> = limits
                .iter()
                .map(|l| format!("{} {}", l.name, to_user::used(l.used)))
                .collect();
            Some(format!("{}: {}", provider.name(), limits.join(", ")))
        });
        known.collect::<Vec<_>>().join("\n")
    }

    fn look_into(&mut self, alarm: &Alarm, window: &mut Window, cx: &mut Context<Self>) {
        self.select(None, window, cx);
        let prompt = to_model::find_alarm_cause(&alarm.line(), &self.follow.guide);
        self.start_with_one(prompt, to_user::cause_of(&alarm.name), None, cx);
    }

    fn put_away(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(job) = self.job_mut(id) {
            job.unread = false;
        }
        self.save_job(id, cx);
        cx.notify();
    }

    fn jobs_of(&self, group: Group) -> Vec<&Job> {
        let order = view::rail_order(&self.jobs, "", false).into_iter();
        let places = self.shelf.places();
        let here = |job: &&Job| places.of(job).is_some_and(|spot| spot.0 == self.shelf.area);
        let order = order.filter(|job| !self.is_split() || here(job));
        let mut jobs: Vec<_> = order
            .filter(|job| match group {
                Group::Waiting => job.waiting().is_some(),
                Group::Running => job.is_running() && !job.asking,
                Group::Parked => job.is_parked(),
                Group::Recent => job.waiting().is_none() && !job.is_running() && !job.is_parked(),
                _ => false,
            })
            .collect();
        if group == Group::Recent {
            jobs.sort_by_key(|job| self.look_order(job));
        }
        jobs
    }

    pub(super) fn empty_desk(&self, cx: &mut Context<Self>) -> AnyElement {
        let list = div()
            .id("summary")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.desk_scroll)
            .on_scroll(|event, window, _| page_scrolls(event, window))
            .child(
                v_flex()
                    .w_full()
                    .min_h_full()
                    .max_w(px(868.))
                    .mx_auto()
                    .px_6()
                    .pb_4()
                    .gap_8()
                    .justify_center()
                    .map(|this| match self.has_helper() {
                        true => this.child(self.helper_stage(cx)),
                        false => this.child(self.half_summary()),
                    })
                    .children(
                        self.new_in
                            .is_none()
                            .then(|| self.groups_view(cx))
                            .flatten(),
                    ),
            );
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(list)
            .children(
                view::fades(&self.desk_scroll, cx.theme().background)
                    .into_iter()
                    .flatten(),
            )
            .into_any_element()
    }

    pub(super) fn summary(&self) -> String {
        if let Some(id) = &self.new_in {
            let name = self.shelf.project(id).map(|p| p.name.as_str());
            return to_user::new_job_in(name.unwrap_or_default());
        }
        to_user::summary(
            self.jobs_of(Group::Waiting).len(),
            self.jobs_of(Group::Running).len(),
            if self.has_helper() {
                self.alarms.len()
            } else {
                0
            },
        )
    }

    fn helper_stage(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let reminder = self.follow.current().cloned();
        let title = match &reminder {
            Some(reminder) => reminder.text.clone(),
            None => self.summary(),
        };
        let hint = match &reminder {
            Some(_) => None,
            None if self.alarms_missed >= 3 => Some(to_user::NO_ALARM_LIST),
            None if self.looking => Some(to_user::ALSO_LOOKING),
            None => None,
        };
        let choices = reminder.map(|reminder| {
            let choices = reminder.choices.iter().enumerate().map(|(ix, choice)| {
                Button::new(("choice", ix))
                    .small()
                    .when(ix == 0, |this| this.primary())
                    .label(choice.label.clone())
                    .tooltip(format!("⌃{}", ix + 1))
                    .on_click(cx.listener(move |this, _, window, cx| this.choose(ix, window, cx)))
            });
            h_flex()
                .gap_2()
                .flex_wrap()
                .children(choices.collect::<Vec<_>>())
                .child(
                    Button::new("later")
                        .ghost()
                        .small()
                        .label(to_user::NOT_NOW)
                        .tooltip("⌃0")
                        .on_click(cx.listener(|this, _, _, cx| this.put_off(false, cx))),
                )
                .child(
                    Button::new("never")
                        .ghost()
                        .small()
                        .label(to_user::NEVER)
                        .tooltip("⌃⌫")
                        .on_click(cx.listener(|this, _, _, cx| this.put_off(true, cx))),
                )
        });
        let asks = self.talk_open || !self.talk.lines.is_empty();
        let idle = choices.is_none() && !asks;
        let bubble = v_flex()
            .flex_1()
            .min_w_0()
            .gap_3()
            .child(
                div()
                    .map(|this| match title.chars().count() > 90 {
                        true => this.text_base(),
                        false => this.text_xl().font_weight(FontWeight::MEDIUM),
                    })
                    .child(title),
            )
            .children(hint.map(|hint| div().text_sm().text_color(muted).child(hint)))
            .children(choices)
            .when(!self.talk.lines.is_empty(), |this| {
                this.child(self.talk_view(cx))
            })
            .when(idle, |this| this.child(self.helper_buttons(cx)))
            .when(asks, |this| this.child(self.talk_row(cx)));
        h_flex()
            .w_full()
            .flex_shrink_0()
            .items_center()
            .gap_5()
            .child(
                div()
                    .id("helper-stage")
                    .ml(px(-20.))
                    .mr(px(-20.))
                    .role(Role::Button)
                    .aria_label(to_user::WHAT_DID_I_FORGET)
                    .cursor_pointer()
                    .child(self.helper("helper-big", HELPER))
                    .on_click(cx.listener(|this, _, _, cx| this.look_around(true, cx))),
            )
            .child(bubble)
    }

    fn helper_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_2()
            .child(
                Button::new("forgot")
                    .small()
                    .label(to_user::WHAT_DID_I_FORGET)
                    .tooltip(to_user::FORGOT_KEYS)
                    .disabled(self.looking)
                    .on_click(cx.listener(|this, _, _, cx| this.look_around(true, cx))),
            )
            .child(
                Button::new("ask")
                    .small()
                    .ghost()
                    .label(to_user::ASK_HELPER)
                    .on_click(cx.listener(|this, _, window, cx| this.ask_helper(window, cx))),
            )
    }

    fn talk_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let last = self.talk.lines.len() - 1;
        let lines = self.talk.lines.iter().enumerate().map(|(ix, line)| {
            if line.mine {
                return div()
                    .flex_shrink_0()
                    .text_sm()
                    .text_color(muted)
                    .child(line.text.clone())
                    .into_any_element();
            }
            let working = ix == last && self.is_talking();
            if working && line.text.is_empty() {
                return h_flex()
                    .flex_shrink_0()
                    .gap_2()
                    .text_sm()
                    .text_color(muted)
                    .child(breathing_dot("helper-thinks", cx.theme().warning))
                    .child(to_user::THINKING)
                    .into_any_element();
            }
            div()
                .flex_shrink_0()
                .child(
                    TextView::new(&line.view)
                        .on_link_click({
                            let (this, id) = (cx.entity().downgrade(), None::<String>);
                            move |link, _, _, cx| {
                                this.update(cx, |this, cx| this.open_link(link, id.as_deref(), cx))
                                    .ok();
                            }
                        })
                        .selectable(true)
                        .stream_fade(working),
                )
                .into_any_element()
        });
        let offers = self.talk.offers.iter().enumerate().map(|(ix, offer)| {
            Button::new(("offer", ix))
                .small()
                .when(ix == 0, |this| this.primary())
                .label(offer.label.clone())
                .on_click(cx.listener(move |this, _, window, cx| this.take_offer(ix, window, cx)))
        });
        let offers: Vec<_> = offers.collect();
        v_flex()
            .gap_3()
            .child(
                scroll_box("talk", v_flex().max_h(px(280.)).gap_2().children(lines))
                    .track(&self.talk.scroll),
            )
            .when(!offers.is_empty(), |this| {
                this.child(h_flex().gap_2().flex_wrap().children(offers))
            })
    }

    fn talk_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let send = match self.is_talking() {
            true => stop_button("hush", cx)
                .on_click(cx.listener(|this, _, _, cx| this.stop_talking(cx)))
                .into_any_element(),
            false if self.talk_box.read(cx).value().trim().is_empty() => Button::new("forgot")
                .small()
                .ghost()
                .label(to_user::WHAT_DID_I_FORGET)
                .tooltip(to_user::FORGOT_KEYS)
                .disabled(self.looking)
                .on_click(cx.listener(|this, _, _, cx| this.look_around(true, cx)))
                .into_any_element(),
            false => Button::new("talk")
                .small()
                .label(to_user::SAY)
                .tooltip("Enter")
                .on_click(cx.listener(|this, _, window, cx| this.submit_talk(window, cx)))
                .into_any_element(),
        };
        h_flex()
            .w_full()
            .gap_2()
            .child(div().flex_1().min_w_0().child(Input::new(&self.talk_box)))
            .child(send)
    }

    fn group_rows(&self, group: Group, cx: &mut Context<Self>) -> Vec<AnyElement> {
        match group {
            Group::Watching => {
                let watches = self.watches.iter();
                watches.map(|watch| self.watch_row(watch, cx)).collect()
            }
            Group::Alarms => {
                let alarms = self.alarms.iter().enumerate();
                alarms.map(|(ix, a)| self.alarm_row(ix, a, cx)).collect()
            }
            Group::Limits => self.limit_rows(cx),
            _ => {
                let jobs = self.jobs_of(group).into_iter();
                jobs.map(|job| self.job_row(group, job, cx)).collect()
            }
        }
    }

    fn group_size(&self, group: Group) -> usize {
        match group {
            Group::Watching | Group::Alarms | Group::Limits if !self.has_helper() => 0,
            Group::Watching => self.watches.len(),
            Group::Alarms => self.alarms.len(),
            Group::Limits => self.limits.values().filter(|known| known.is_ok()).count(),
            _ => self.jobs_of(group).len(),
        }
    }

    /// Stays where it is while the user looks at it, even if something more urgent comes.
    pub fn shown_group(&self) -> Option<Group> {
        let filled = |group: &Group| self.group_size(*group) > 0;
        if let Some(group) = self.desk_tab.get().filter(filled) {
            return Some(group);
        }
        let first = [Group::Waiting, Group::Alarms, Group::Running, Group::Recent];
        let group = first.into_iter().chain(GROUPS).find(filled);
        self.desk_tab.set(group);
        group
    }

    fn groups_view(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let shown = self.shown_group()?;
        let rows = self.group_rows(shown, cx);
        let ground = cx.theme().background;
        let slide = Animation::new(SLIDE).with_easing(ease_out_quint());
        let list = scroll_box(
            SharedString::from(format!("rows-{shown:?}")),
            v_flex().h(px(LIST)).children(rows),
        )
        .track(&self.rows_scroll)
        .on(ground, px(0.));
        let list = div().relative().w_full().child(list).with_animation(
            SharedString::from(format!("group-{shown:?}")),
            slide,
            |this, delta| this.opacity(delta).top(px(8. * (1. - delta))),
        );
        Some(
            v_flex()
                .w_full()
                .flex_shrink_0()
                .gap_2()
                .child(self.group_tabs(shown, cx))
                .child(list),
        )
    }

    fn group_tabs(&self, shown: Group, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let places = &self.tab_places;
        let groups = GROUPS
            .into_iter()
            .map(|group| (group, self.group_size(group)));
        let tabs = groups.filter(|(_, size)| *size > 0).map(|(group, size)| {
            let counted = !matches!(group, Group::Recent | Group::Limits);
            let urgent = match group {
                Group::Alarms => cx.theme().danger,
                _ => muted,
            };
            let places = places.clone();
            let measure = canvas(
                move |bounds, window, _| {
                    let place = (f32::from(bounds.left()), f32::from(bounds.size.width));
                    if places.borrow_mut().insert(group, place) != Some(place) {
                        window.on_next_frame(|window, _| window.refresh());
                    }
                },
                |_, _, _, _| {},
            );
            h_flex()
                .id(group.name())
                .debug_selector(move || format!("group-{group:?}"))
                .role(Role::Tab)
                .aria_label(group.name())
                .relative()
                .flex_shrink_0()
                .h(px(TAB))
                .px_3()
                .gap_1p5()
                .text_sm()
                .cursor_pointer()
                .child(measure.absolute().inset_0())
                .when(group != shown, |this| this.text_color(muted))
                .hover(|this| this.text_color(cx.theme().foreground))
                .child(group.name())
                .when(counted, |this| {
                    this.child(div().text_color(urgent).child(size.to_string()))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.desk_tab.set(Some(group));
                    this.rows_scroll = ScrollHandle::new();
                    cx.notify();
                }))
        });
        let tabs: Vec<_> = tabs.collect();
        let row = self.tabs_left.clone();
        let origin = row.get();
        let measure = canvas(
            move |bounds, _, _| row.set(f32::from(bounds.left())),
            |_, _, _, _| {},
        );
        let color = cx.theme().secondary;
        let thumb = places.borrow().get(&shown).map(|(left, wide)| {
            let (left, wide) = (left - origin, *wide);
            glide("group-left", left, SLIDE, move |left| {
                glide("group-wide", wide, SLIDE, move |wide| {
                    let thumb = div().absolute().left(px(left)).w(px(wide)).h(px(TAB));
                    thumb.rounded_full().bg(color)
                })
            })
        });
        h_flex()
            .relative()
            .w_full()
            .child(measure.absolute().inset_0())
            .children(thumb)
            .children(tabs)
    }

    fn row(&self, id: String, label: String, cx: &App) -> Stateful<Div> {
        h_flex()
            .id(SharedString::from(id))
            .role(Role::Button)
            .aria_label(label)
            .w_full()
            .flex_shrink_0()
            .h(px(ROW))
            .px_3()
            .gap_3()
            .text_sm()
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .hover(|this| this.bg(cx.theme().foreground.opacity(0.06)))
    }

    fn job_row(&self, group: Group, job: &Job, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let working = job.working();
        let place = self.place(job).filter(|_| group == Group::Recent);
        let color = match (job.waiting(), working) {
            (Some(Waiting::Asking), _) => cx.theme().warning,
            (Some(Waiting::Failed), _) => cx.theme().danger,
            (Some(Waiting::Finished), _) => cx.theme().primary,
            (None, Some(answer)) => provider_color(answer.provider),
            _ => muted.opacity(0.4),
        };
        let note = match (job.waiting(), working) {
            (Some(Waiting::Asking), _) => to_user::ASKING.to_string(),
            (Some(Waiting::Failed), _) => to_user::FAILED.into(),
            (None, Some(_)) => view::doing(job),
            _ => to_user::ago(now_millis().saturating_sub(job.updated_at)),
        };
        let id = job.id.clone();
        let seen = job.id.clone();
        let done = group == Group::Waiting && !job.asking;
        self.row(format!("desk-{id}"), job.title.clone(), cx)
            .map(|this| match group {
                Group::Recent => this,
                Group::Running => this.child(breathing_dot(
                    SharedString::from(format!("run-{id}")),
                    color,
                )),
                _ => this.child(dot(color)),
            })
            .child(whole_name("name", job.title.clone(), job.whole_title(), 0.).flex_1())
            .when_some(place, |this, place| {
                let name = div().flex_shrink_0().max_w(px(110.)).truncate();
                this.child(name.text_xs().text_color(muted).child(place.project))
                    .when(!self.is_split(), |this| {
                        this.child(div().text_xs().text_color(muted).child(place.area))
                    })
            })
            .when(group != Group::Recent, |this| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .max_w(px(150.))
                        .truncate()
                        .text_xs()
                        .text_color(muted)
                        .child(note),
                )
            })
            .when(done, |this| {
                this.child(
                    Button::new(SharedString::from(format!("seen-{seen}")))
                        .ghost()
                        .xsmall()
                        .label(to_user::PUT_AWAY)
                        .text_color(muted)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.put_away(&seen, cx)
                        })),
                )
            })
            .on_click(
                cx.listener(move |this, _, window, cx| this.select(Some(id.clone()), window, cx)),
            )
            .into_any_element()
    }

    fn watch_row(&self, watch: &Watch, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let (job, id) = (watch.job.clone(), watch.id.clone());
        self.row(format!("desk-watch-{id}"), watch.reason.clone(), cx)
            .child(breathing_dot(
                SharedString::from(format!("desk-watching-{id}")),
                provider_color(watch.agent),
            ))
            .child(whole_name("name", watch.reason.clone(), watch.reason.clone(), 0.).flex_1())
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(muted)
                    .child(to_user::watch_pace(watch)),
            )
            .child(
                Button::new(SharedString::from(format!("desk-end-{id}")))
                    .ghost()
                    .xsmall()
                    .label(to_user::STOP_WATCHING)
                    .text_color(muted)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.stop_watching(&id, cx)
                    })),
            )
            .on_click(
                cx.listener(move |this, _, window, cx| this.select(Some(job.clone()), window, cx)),
            )
            .into_any_element()
    }

    fn alarm_row(&self, ix: usize, alarm: &Alarm, cx: &mut Context<Self>) -> AnyElement {
        let color = match alarm.critical {
            true => cx.theme().danger,
            false => cx.theme().warning,
        };
        let name = match alarm.text.is_empty() {
            true => alarm.name.clone(),
            false => alarm.text.clone(),
        };
        let alarm = alarm.clone();
        h_flex()
            .w_full()
            .flex_shrink_0()
            .h(px(ROW))
            .px_3()
            .gap_3()
            .text_sm()
            .child(dot(color))
            .child(whole_name(("alarm-name", ix), name.clone(), name, 0.).flex_1())
            .child(
                Button::new(("alarm", ix))
                    .ghost()
                    .xsmall()
                    .label(to_user::LOOK_INTO_IT)
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.look_into(&alarm, window, cx)),
                    ),
            )
            .into_any_element()
    }

    fn limit_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let now = now_millis() / 1000;
        let fullest = |provider: Provider| {
            let limits = self.limits.get(&provider)?.as_ref().ok()?;
            let live = limits.iter().filter(|l| l.resets.is_none_or(|at| at > now));
            live.max_by_key(|l| l.used)
                .map(|l| (l.name.clone(), l.used))
        };
        let known = Provider::ALL.into_iter();
        let known = known.filter_map(|p| Some((p, fullest(p)?)));
        known
            .map(|(provider, (name, used))| {
                let color = match used >= NEARLY_FULL {
                    true => cx.theme().danger,
                    false => provider_color(provider),
                };
                let own = format!("{}, ", provider.name());
                let short = to_user::capital(name.strip_prefix(&own).unwrap_or(&name));
                let part = relative(gauge::left_of(used) as f32 / 100.);
                self.row(format!("desk-limit-{}", provider.name()), name.clone(), cx)
                    .child(dot(provider_color(provider)))
                    .child(div().w(px(64.)).flex_shrink_0().child(provider.name()))
                    .child(
                        div()
                            .flex_1()
                            .h_1()
                            .rounded_full()
                            .bg(cx.theme().foreground.opacity(0.12))
                            .child(div().h_full().w(part).rounded_full().bg(color)),
                    )
                    .child(
                        div()
                            .w(px(104.))
                            .flex_shrink_0()
                            .truncate()
                            .text_right()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("{short} %{}", gauge::left_of(used))),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_limits(cx)))
                    .into_any_element()
            })
            .collect()
    }
}
