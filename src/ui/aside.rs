//! News from the other jobs, without leaving the one on the screen: a small pill that says
//! how many work, and a card that slides in when one of them waits for the user.
use super::view::{breathing_dot, dot, provider_color};
use super::*;
use crate::island::{Row, Shown};
use gpui_kit::{
    component::{
        ActiveTheme as _, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::Input,
        text::TextView,
        v_flex,
    },
    prelude::FluentBuilder as _,
};

const SLIDE: Duration = Duration::from_millis(260);
/// News without a question leaves by itself after this.
const LINGER: Duration = Duration::from_secs(15);
const PILL: f32 = 225.;
const PILL_OPEN: f32 = 380.;
const LINE: f32 = 50.;
const LINES: usize = 7;

pub(super) struct Toast {
    pub(super) job: String,
    born: u64,
    /// Last words of the answer, where the question is.
    words: Entity<TextViewState>,
}

impl Workspace {
    pub fn toast(&self) -> Option<&str> {
        self.toasts.first().map(|toast| toast.job.as_str())
    }

    /// As if the last question had been asked somewhere else.
    #[doc(hidden)]
    pub fn forget_seen(&mut self, id: &str) {
        let sessions = self.job_mut(id).map(|job| job.sessions.values_mut());
        sessions.into_iter().flatten().for_each(|s| s.turns = 0);
    }

    pub fn reply_box(&self) -> &Entity<InputState> {
        &self.reply_box
    }

    /// Something in another job is ready for the user.
    pub(super) fn tell_of(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.selected.as_deref() == Some(id) && self.settings_page.is_none() {
            return;
        }
        let Some(job) = self.job(id) else {
            return;
        };
        let words = view::last_words(job);
        let born = now_millis();
        let toast = Toast {
            job: id.into(),
            born,
            words: cx.new(|cx| TextViewState::markdown(&words, cx)),
        };
        self.toasts.retain(|toast| toast.job != id);
        self.toasts.push(toast);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LINGER).await;
                let stays = this.update(cx, |this, cx| this.lingers(born, cx));
                if !stays.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn lingers(&mut self, born: u64, cx: &mut Context<Self>) -> bool {
        let Some(ix) = self.toasts.iter().position(|t| t.born == born) else {
            return false;
        };
        let asks = self
            .job(&self.toasts[ix].job)
            .is_some_and(|j| j.waiting() == Some(Waiting::Asking));
        let writing = !self.reply_box.read(cx).value().is_empty();
        if asks || writing || !self.window_active || ix > 0 {
            return true;
        }
        self.toasts.remove(ix);
        cx.notify();
        false
    }

    /// Lets go of cards whose job was opened or went on.
    pub(super) fn tidy_toasts(&mut self) {
        let on_screen = self.settings_page.is_none();
        let open = self.selected.clone().filter(|_| on_screen);
        let mut toasts = std::mem::take(&mut self.toasts);
        toasts.retain(|toast| {
            let waits = self.job(&toast.job).is_some_and(|j| j.waiting().is_some());
            waits && open.as_ref() != Some(&toast.job)
        });
        self.toasts = toasts;
    }

    pub(super) fn dismiss_toast(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.toasts.is_empty() {
            self.toasts.remove(0);
        }
        self.leave_reply(window, cx);
    }

    fn leave_reply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reply_box
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.composer
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    /// The user's answer to an agent that stopped to ask; it goes on in the same place.
    pub fn reply_in(
        &mut self,
        id: &str,
        agent: Option<Provider>,
        text: String,
        cx: &mut Context<Self>,
    ) -> bool {
        if text.trim().is_empty() || self.job(id).is_none_or(Job::is_running) {
            return false;
        }
        let step = Step::said(0, text.clone());
        self.go_on(id, agent, vec![step], text, cx)
    }

    pub(super) fn submit_reply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.reply_box.read(cx).value().trim().to_string();
        self.reply_from_toast(text, window, cx);
    }

    fn reply_from_toast(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.toasts.first().map(|t| t.job.clone()) else {
            return;
        };
        if self.reply_in(&id, None, text, cx) {
            self.toasts.retain(|t| t.job != id);
            self.leave_reply(window, cx);
        }
    }

    pub(super) fn toast_view(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let toast = self.toasts.first()?;
        let job = self.job(&toast.job)?;
        let muted = cx.theme().muted_foreground;
        let (state, color) = match job.waiting()? {
            Waiting::Asking => (to_user::ASKING, cx.theme().warning),
            Waiting::Failed => (to_user::FAILED, cx.theme().danger),
            Waiting::Finished => (to_user::FINISHED, cx.theme().primary),
        };
        let more = self.toasts.len() - 1;
        let mut questions = self.questions.iter().map(|p| &p.question);
        let question = questions.find(|q| q.job == job.id);
        let open = job.id.clone();
        let header = h_flex()
            .gap_2()
            .text_sm()
            .child(dot(color))
            .child(
                div()
                    .id("toast-title")
                    .role(Role::Button)
                    .aria_label(job.title.clone())
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .hover(|this| this.underline())
                    .child(job.title.clone())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select(Some(open.clone()), window, cx)
                    })),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(muted)
                    .child(state),
            )
            .when(more > 0, |this| {
                this.child(div().flex_shrink_0().text_xs().child(format!("+{more}")))
            })
            .child(
                Button::new("toast-close")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .tooltip(to_user::CLOSE)
                    .on_click(cx.listener(|this, _, window, cx| this.dismiss_toast(window, cx))),
            );
        let body = match question {
            Some(question) => {
                let answer =
                    |id: &'static str, label, yes: bool, cx: &mut Context<Self>| {
                        let job = question.job.clone();
                        Button::new(id)
                            .small()
                            .label(label)
                            .map(|this| if yes { this.primary() } else { this.ghost() })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.answer_question_of(&job, yes, cx)
                            }))
                    };
                v_flex()
                    .gap_2()
                    .text_sm()
                    .child(question.reason.clone())
                    .child(
                        div()
                            .p_2()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().muted)
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_xs()
                            .line_clamp(4)
                            .child(question.action.clone()),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(answer("toast-yes", to_user::YES, true, cx))
                            .child(answer("toast-no", to_user::NO, false, cx)),
                    )
            }
            None => {
                let choices = job.choices().into_iter().enumerate().map(|(ix, choice)| {
                    let text = choice.clone();
                    Button::new(("toast-choice", ix))
                        .small()
                        .when(ix == 0, |this| this.primary())
                        .label(choice)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.reply_from_toast(text.clone(), window, cx)
                        }))
                });
                let choices: Vec<_> = choices.collect();
                v_flex()
                    .gap_3()
                    .text_sm()
                    .child(
                        div()
                            .id("toast-words")
                            .max_h(px(180.))
                            .overflow_y_scroll()
                            .child(TextView::new(&toast.words).selectable(true).on_link_click({
                                let (this, id) = (cx.entity().downgrade(), Some(toast.job.clone()));
                                move |link, _, _, cx| {
                                    this.update(cx, |this, cx| {
                                        this.open_link(link, id.as_deref(), cx)
                                    })
                                    .ok();
                                }
                            })),
                    )
                    .when(!choices.is_empty(), |this| {
                        this.child(h_flex().gap_2().flex_wrap().children(choices))
                    })
                    .child(Input::new(&self.reply_box).small())
            }
        };
        let card = v_flex()
            .id("toast")
            .occlude()
            .absolute()
            .bottom_3()
            .w(px(380.))
            .p_4()
            .gap_3()
            .rounded(cx.theme().radius * 2.)
            .border_1()
            .border_color(color.opacity(0.5))
            .bg(cx.theme().popover)
            .shadow_lg()
            .child(header)
            .child(body)
            .with_animation(
                SharedString::from(format!("toast-{}-{}", toast.job, toast.born)),
                Animation::new(SLIDE).with_easing(ease_out_quint()),
                |this, delta| this.opacity(delta).right(px(16. - (1. - delta) * 396.)),
            );
        Some(card.into_any_element())
    }

    /// Everything that works or waits, the job on the screen included.
    fn active(&self) -> Vec<&Job> {
        let order = view::rail_order(&self.jobs, "", false).into_iter();
        order
            .filter(|j| j.is_running() || j.waiting().is_some())
            .collect()
    }

    /// What the menu bar shows; nothing while no job works or waits.
    pub fn island(&self) -> Option<Shown> {
        let jobs = self.active();
        let working = jobs.iter().filter(|j| j.is_running() && !j.asking).count();
        let waiting = jobs.len() - working;
        let rows = jobs.iter().take(4).map(|job| {
            let color = match (job.waiting(), job.working()) {
                (Some(Waiting::Asking), _) => 0xFACC15,
                (Some(Waiting::Failed), _) => 0xEF4444,
                (_, Some(answer)) => view::provider_rgb(answer.provider),
                _ => 0xFFFFFF,
            };
            Row::new(&job.id, &job.title, &view::doing(job), color)
        });
        (!jobs.is_empty()).then(|| Shown {
            working,
            waiting,
            summary: to_user::busy(working, waiting),
            rows: rows.collect(),
            question: jobs.iter().find_map(|job| self.asked_by(job)),
        })
    }

    /// The question of a job that can be answered with a press.
    pub(super) fn asked_by(&self, job: &Job) -> Option<island::Question> {
        if job.waiting() != Some(Waiting::Asking) {
            return None;
        }
        let mut questions = self.questions.iter().map(|p| &p.question);
        Some(match questions.find(|q| q.job == job.id) {
            Some(q) => island::Question::permission(&job.id, &job.title, &q.reason, &q.action),
            None => {
                let words = view::last_words(job);
                island::Question::choice(&job.id, &job.title, &words, job.choices())
            }
        })
    }

    pub(super) fn pill(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let jobs = self.active();
        let here = |job: &Job| self.selected.as_ref() == Some(&job.id);
        // The summary already shows all of this.
        if self.selected.is_none() || jobs.iter().all(|j| here(j)) {
            return None;
        }
        let muted = cx.theme().muted_foreground;
        let working = jobs.iter().filter(|j| j.is_running() && !j.asking).count();
        let waiting = jobs.len() - working;
        let open = self.peeking == Some(true);
        let head = h_flex()
            .h(px(32.))
            .flex_shrink_0()
            .px_3()
            .gap_2()
            .text_sm()
            .when(working > 0, |this| {
                this.child(breathing_dot(
                    "pill-works",
                    provider_color(Provider::Claude),
                ))
            })
            .when(waiting > 0, |this| this.child(dot(cx.theme().warning)))
            .child(div().truncate().child(match open {
                true => to_user::tables(jobs.len(), working, waiting),
                false => to_user::busy(working, waiting),
            }));
        let shown = jobs.len().min(LINES);
        let lines: Vec<_> = jobs
            .iter()
            .take(shown)
            .filter(|_| open)
            .map(|job| self.pill_line(job, here(job), cx))
            .collect();
        let rest = jobs.len() - shown;
        let tall = 40. + shown as f32 * LINE + if rest > 0 { 24. } else { 0. };
        let (from, to) = match self.peeking {
            None => ((PILL, 32.), (PILL, 32.)),
            Some(true) => ((PILL, 32.), (PILL_OPEN, tall)),
            Some(false) => ((PILL_OPEN, tall), (PILL, 32.)),
        };
        let pill = v_flex()
            .id("pill")
            .occlude()
            .absolute()
            .top(px(10.))
            .right(px(24.))
            .overflow_hidden()
            .rounded(px(16.))
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .when(open, |this| this.shadow_lg())
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                this.peeking = Some(*over);
                cx.notify();
            }))
            .child(head)
            .children(lines)
            .when(open && rest > 0, |this| {
                let rest = div().px_3().text_xs().text_color(muted);
                this.child(rest.child(to_user::more(jobs.len() - shown)))
            })
            .with_animation(
                SharedString::from(format!("pill-{:?}", self.peeking)),
                Animation::new(SLIDE).with_easing(ease_out_quint()),
                move |this, delta| {
                    let at = |from: f32, to: f32| px(from + (to - from) * delta);
                    this.w(at(from.0, to.0)).h(at(from.1, to.1))
                },
            );
        Some(pill.into_any_element())
    }

    fn pill_line(&self, job: &Job, here: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = job.id.clone();
        let muted = cx.theme().muted_foreground;
        let mark = match (job.working(), job.waiting()) {
            (_, Some(Waiting::Asking)) => dot(cx.theme().warning).into_any_element(),
            (Some(answer), _) => {
                let name = SharedString::from(format!("pill-{id}"));
                breathing_dot(name, provider_color(answer.provider)).into_any_element()
            }
            (_, Some(Waiting::Failed)) => dot(cx.theme().danger).into_any_element(),
            _ => dot(cx.theme().primary).into_any_element(),
        };
        let since = to_user::lasting(now_millis().saturating_sub(job.updated_at));
        h_flex()
            .id(SharedString::from(format!("pill-line-{id}")))
            .role(Role::Button)
            .aria_label(job.title.clone())
            .w_full()
            .h(px(LINE))
            .flex_shrink_0()
            .px_3()
            .gap_3()
            .cursor_pointer()
            .hover(|this| this.bg(cx.theme().foreground.opacity(0.06)))
            .child(mark)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().truncate().child(job.title.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .truncate()
                            .child(view::doing(job)),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(muted)
                    .child(match here {
                        true => to_user::YOU_ARE_HERE.to_string(),
                        false if job.is_running() => since,
                        false => String::new(),
                    }),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.peeking = None;
                this.select(Some(id.clone()), window, cx)
            }))
            .into_any_element()
    }
}
