use super::{view::rail_order, *};
use crate::{find::Found, texts::to_user};
use gpui_kit::{
    component::{
        ActiveTheme as _, Icon, IconName, Sizable as _, button::Button, h_flex, input::Input,
        v_flex,
    },
    prelude::FluentBuilder as _,
};

const ARRIVE: Duration = Duration::from_millis(220);
const RECENT: usize = 8;
const MOST: usize = 60;

impl Workspace {
    pub(super) fn find_job(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.searching, true) {
            self.search
                .update(cx, |state, cx| state.set_value("", window, cx));
            self.search_messages(cx);
        }
        self.rail_open = false;
        self.search_cursor = 0;
        self.search.update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    pub(super) fn leave_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.searching = false;
        self.search
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.search_messages(cx);
        self.rest(window, cx);
        cx.notify();
    }

    pub(super) fn search_messages(&mut self, cx: &mut Context<Self>) {
        let query = Query::new(&self.search.read(cx).value());
        self.search_cursor = 0;
        self.search_scroll.set_offset(Point::default());
        cx.notify();
        if query.is_empty() {
            (self.found, self.search_waits) = (Some(HashMap::new()), None);
            return;
        }
        self.found = None;
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let root = self.backend.store.root().to_path_buf();
        let runtime = self.backend.runtime.clone();
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOVER).await;
            let work = runtime.spawn_blocking(move || find::in_messages(&root, &query, &stopped));
            let found = work.await.unwrap_or_default();
            this.update(cx, |this, cx| {
                this.found = Some(found);
                cx.notify();
            })
            .ok();
        });
        self.search_waits = Some((task, StopOnDrop(stop)));
    }

    /// Chats with the words in the title come first, then those with them in the messages.
    pub fn search_results(&self, cx: &App) -> Vec<(&Job, Option<&Found>)> {
        let text = self.search.read(cx).value();
        if Query::new(&text).is_empty() {
            let recents = self.recents().into_iter().take(RECENT);
            return recents.map(|job| (job, None)).collect();
        }
        let found = self.found.as_ref();
        let found = |job: &Job| found.and_then(|found| found.get(&job.id));
        let titled = rail_order(&self.jobs, &text, false);
        let named: HashSet<&str> = titled.iter().map(|j| j.id.as_str()).collect();
        let more = rail_order(&self.jobs, "", false).into_iter();
        let more = more.filter(|j| !named.contains(j.id.as_str()) && found(j).is_some());
        let all = titled.iter().copied().chain(more);
        all.take(MOST).map(|job| (job, found(job))).collect()
    }

    pub fn is_searching_messages(&self) -> bool {
        self.found.is_none()
    }

    pub(super) fn step_result(&mut self, by: isize, cx: &mut Context<Self>) {
        let last = self.search_results(cx).len().saturating_sub(1);
        self.search_cursor = self.search_cursor.saturating_add_signed(by).min(last);
        self.search_scroll.scroll_to_item(self.search_cursor);
        cx.notify();
    }

    pub(super) fn open_result(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let results = self.search_results(cx);
        let Some((id, turn)) = results
            .get(ix)
            .map(|(j, f)| (j.id.clone(), f.map(|f| f.turn)))
        else {
            return;
        };
        self.leave_search(window, cx);
        self.select(Some(id), window, cx);
        if let Some(turn) = turn {
            self.view_turn(turn, cx);
        }
    }

    fn result(
        &self,
        ix: usize,
        job: &Job,
        found: Option<&Found>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let project = self.project_of(&job.id);
        let project = project.and_then(|id| Some(self.shelf.project(&id)?.name.clone()));
        let ago = to_user::ago(now_millis().saturating_sub(job.updated_at));
        let about = project.into_iter().chain([ago]).collect::<Vec<_>>();
        let words = found.map(|found| {
            let style = HighlightStyle {
                color: Some(cx.theme().foreground),
                font_weight: Some(FontWeight::SEMIBOLD),
                ..Default::default()
            };
            let text = StyledText::new(found.text.clone());
            text.with_highlights([(found.at.clone(), style)])
        });
        v_flex()
            .id(("result", ix))
            .role(Role::Button)
            .aria_label(job.title.clone())
            .flex_shrink_0()
            .px_3()
            .py_2()
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .when(ix == self.search_cursor, |this| {
                this.bg(cx.theme().foreground.opacity(0.08))
            })
            .child(
                h_flex()
                    .gap_3()
                    .child(div().flex_1().min_w_0().truncate().child(job.title.clone()))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(muted)
                            .child(about.join("  ·  ")),
                    ),
            )
            .children(words.map(|words| div().truncate().text_sm().text_color(muted).child(words)))
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                if this.search_cursor != ix {
                    this.search_cursor = ix;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.open_result(ix, window, cx)))
    }

    pub(super) fn search_view(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let typed = !self.search.read(cx).value().trim().is_empty();
        let results = self.search_results(cx).into_iter().enumerate();
        let results: Vec<_> = results
            .map(|(ix, (job, found))| self.result(ix, job, found, cx).into_any_element())
            .collect();
        let note = match (typed, self.found.is_none()) {
            (false, _) => Some(to_user::RECENT_CHATS),
            (true, true) => Some(to_user::SEARCHING_MESSAGES),
            (true, false) => results.is_empty().then_some(to_user::NOTHING_FOUND),
        };
        let panel = v_flex()
            .id("search-panel")
            .key_context("Search")
            .occlude()
            .relative()
            .w(px(640.))
            .max_w(relative(0.9))
            .max_h(relative(0.75))
            .rounded(cx.theme().radius * 2.)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .shadow_lg()
            .overflow_hidden()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                h_flex()
                    .flex_shrink_0()
                    .h(px(56.))
                    .px_4()
                    .gap_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(Icon::new(IconName::Search).text_color(muted))
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.search).large().appearance(false)),
                    )
                    .child(
                        Button::new("close-search")
                            .small()
                            .label(to_user::CLOSE)
                            .on_click(cx.listener(|this, _, window, cx| {
                                cx.stop_propagation();
                                this.leave_search(window, cx)
                            })),
                    ),
            )
            .children(note.map(|note| {
                let note = div().px_5().pt_3().pb_1().text_xs().child(note);
                note.flex_shrink_0().text_color(muted)
            }))
            .child(
                v_flex()
                    .id("results")
                    .flex_1()
                    .min_h_0()
                    .p_2()
                    .track_scroll(&self.search_scroll)
                    .overflow_y_scroll()
                    .children(results),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px_5()
                    .py_2()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .text_color(muted)
                    .child(to_user::SEARCH_KEYS),
            )
            .with_animation(
                "search-arrives",
                Animation::new(ARRIVE).with_easing(ease_out_quint()),
                |this, delta| this.opacity(delta).top(px((1. - delta) * -48.)),
            );
        div()
            .id("search")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(96.))
            .bg(cx.theme().background.opacity(0.7))
            .on_click(cx.listener(|this, _, window, cx| this.leave_search(window, cx)))
            .child(panel)
    }
}
