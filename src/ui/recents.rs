use super::view::{breathing_dot, dot, fades, provider_color, whole_name};
use super::*;
use gpui_kit::{
    component::{ActiveTheme as _, h_flex, v_flex},
    prelude::FluentBuilder as _,
};

const SLIDE: Duration = Duration::from_millis(220);
const SLIP: Duration = Duration::from_millis(110);
const EDGE: f32 = 24.;
const WIDE: f32 = 340.;
const KEPT: usize = 1000;
const LINE: f32 = 30.;
const AHEAD: Pixels = px(400.);
const AREAS: [u32; 5] = [0xA78BFA, 0x2DD4BF, 0xF472B6, 0xA3E635, 0x94A3B8];

#[derive(Clone, PartialEq)]
pub(super) struct Place {
    pub(super) area: String,
    pub(super) project: String,
    pub(super) color: Hsla,
}

fn area_color(at: usize) -> Hsla {
    rgb(AREAS[at % AREAS.len()]).into()
}

#[derive(Default)]
pub(super) struct Recents {
    looked: Vec<String>,
    open: Option<bool>,
    closed: Option<Instant>,
    near: bool,
    pointing: Option<Task<()>>,
    page: usize,
    pages: usize,
    /// Fixed while open so that rows do not move under the pointer.
    order: Vec<String>,
    scroll: ScrollHandle,
}

impl Recents {
    pub(super) fn load(store: &Store) -> Self {
        Self {
            looked: store.looked(),
            ..Self::default()
        }
    }

    pub(super) fn pointer_left(&mut self) {
        self.near = false;
        self.close();
    }

    pub(super) fn close(&mut self) {
        self.pointing = None;
        if self.open == Some(true) {
            (self.open, self.closed) = (Some(false), Some(Instant::now()));
        }
    }
}

impl Workspace {
    pub(super) fn has_looked(&mut self, id: &str) {
        let looked = &mut self.recents.looked;
        if looked.first().is_some_and(|first| first == id) {
            return;
        }
        looked.retain(|old| old != id);
        looked.insert(0, id.into());
        looked.truncate(KEPT);
        self.backend.store.save_looked(looked).ok();
    }

    pub(super) fn look_order(&self, job: &Job) -> (usize, std::cmp::Reverse<u64>) {
        let place = self.recents.looked.iter().position(|id| *id == job.id);
        (
            place.unwrap_or(usize::MAX),
            std::cmp::Reverse(job.updated_at),
        )
    }

    pub fn recents(&self) -> Vec<&Job> {
        let jobs = self.jobs.iter().filter(|job| job.is_listed());
        let mut jobs: Vec<_> = jobs.collect();
        let order = self.recents.order.iter().enumerate();
        let order: HashMap<_, _> = order.map(|(ix, id)| (id.as_str(), ix)).collect();
        jobs.sort_by_key(|job| {
            let kept = order.get(job.id.as_str()).map_or(0, |ix| ix + 1);
            (kept, self.look_order(job))
        });
        jobs
    }

    pub(super) fn place(&self, job: &Job) -> Option<Place> {
        let (at, project) = self.shelf.places().of(job)?;
        let area = &self.shelf.areas[at];
        Some(Place {
            area: area.name.clone(),
            project: area.projects[project].name.clone(),
            color: area_color(at),
        })
    }

    fn recent_groups(&self) -> Vec<(Place, Vec<&Job>)> {
        let mut groups: Vec<(Place, Vec<&Job>)> = Vec::new();
        let page = self.recents.page.max(1);
        for jobs in self.recents().chunks(page).take(self.recents.pages) {
            let start = groups.len();
            for job in jobs {
                let Some(place) = self.place(job) else {
                    continue;
                };
                match groups[start..].iter_mut().find(|(at, _)| *at == place) {
                    Some((_, jobs)) => jobs.push(job),
                    None => groups.push((place, vec![job])),
                }
            }
        }
        groups
    }

    pub fn recents_shown(&self) -> usize {
        let shown = self.recents.page * self.recents.pages;
        shown.min(self.recents().len())
    }

    fn more_recents(&mut self, cx: &mut Context<Self>) {
        let scroll = &self.recents.scroll;
        let left = scroll.max_offset().y + scroll.offset().y;
        if left < AHEAD && self.recents_shown() < self.recents().len() {
            self.recents.pages += 1;
            cx.notify();
        }
    }

    fn recent_group(&self, place: Place, jobs: Vec<&Job>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let ground = theme.popover.blend(theme.foreground.opacity(0.05));
        let head = h_flex()
            .px_2()
            .py_1()
            .gap_2()
            .text_xs()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(place.project),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .max_w(px(120.))
                    .truncate()
                    .text_color(theme.muted_foreground)
                    .child(place.area),
            );
        let radius = theme.radius * 2.;
        let lines = jobs.into_iter().map(|job| self.recent_line(job, cx));
        let lines: Vec<_> = lines.collect();
        v_flex()
            .flex_shrink_0()
            .mx_2()
            .p_1()
            .rounded(radius)
            .bg(ground)
            .child(head)
            .children(lines)
            .into_any_element()
    }

    fn recent_line(&self, job: &Job, cx: &mut Context<Self>) -> AnyElement {
        let id = job.id.clone();
        let here = !self.page_is_open() && self.selected.as_ref() == Some(&id);
        let mark = match (job.waiting(), job.working()) {
            (Some(Waiting::Asking), _) => Some(dot(cx.theme().warning).into_any_element()),
            (Some(Waiting::Failed), _) => Some(dot(cx.theme().danger).into_any_element()),
            (Some(Waiting::Finished), _) => Some(dot(cx.theme().primary).into_any_element()),
            (None, Some(answer)) => {
                let name = SharedString::from(format!("recent-works-{id}"));
                Some(breathing_dot(name, provider_color(answer.provider)).into_any_element())
            }
            (None, None) => None,
        };
        let state = match (job.waiting(), job.working()) {
            (Some(Waiting::Asking), _) => Some(to_user::ASKING),
            (Some(Waiting::Failed), _) => Some(to_user::FAILED),
            (Some(Waiting::Finished), _) => Some(to_user::FINISHED),
            (None, Some(answer)) => Some(super::view::busy_with(answer)),
            (None, None) => None,
        };
        let ago = to_user::ago(now_millis().saturating_sub(job.updated_at));
        h_flex()
            .id(SharedString::from(format!("recent-{id}")))
            .group("recent")
            .relative()
            .role(Role::Button)
            .aria_label(job.title.clone())
            .w_full()
            .h(px(LINE))
            .flex_shrink_0()
            .px_2()
            .gap_2()
            .text_sm()
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .when(here, |this| {
                this.bg(cx.theme().secondary)
                    .font_weight(FontWeight::SEMIBOLD)
            })
            .hover(|this| this.bg(cx.theme().secondary))
            .child(whole_name("name", job.title.clone(), job.whole_title(), 64.).flex_1())
            .children(state.map(|state| {
                let state = div().flex_shrink_0().child(state).text_xs();
                state.text_color(cx.theme().muted_foreground)
            }))
            .children(mark)
            .child(
                h_flex()
                    .absolute()
                    .right_0()
                    .top_0()
                    .h_full()
                    .px_2()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().secondary)
                    .invisible()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .group_hover("recent", |this| this.visible())
                    .child(ago),
            )
            .on_click(
                cx.listener(move |this, _, window, cx| this.select(Some(id.clone()), window, cx)),
            )
            .into_any_element()
    }

    pub fn recents_open(&self) -> bool {
        self.recents.open == Some(true)
    }

    /// GPUI hover does not end when the pointer leaves the window.
    pub(super) fn mouse_near_edge(
        &mut self,
        event: &MouseMoveEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if event.pressed_button.is_some() || cx.has_active_drag() {
            return;
        }
        let wide = if self.recents_open() { WIDE } else { EDGE };
        let over = event.position.x >= window.viewport_size().width - px(wide);
        if self.recents.near == over {
            return;
        }
        self.recents.near = over;
        if over && !self.recents_open() {
            self.reset_recents(window);
        }
        let rest = match over {
            true => Duration::from_millis(self.settings.side_after),
            false => SLIP,
        };
        self.recents.pointing = Some(cx.spawn(async move |this, cx| {
            if !rest.is_zero() {
                cx.background_executor().timer(rest).await;
            }
            this.update(cx, |this, cx| {
                if this.recents_open() != over {
                    this.recents.open = Some(over);
                    this.recents.closed = (!over).then(Instant::now);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    fn reset_recents(&mut self, window: &Window) {
        let lines = f32::from(window.viewport_size().height) / LINE;
        (self.recents.page, self.recents.pages) = (lines as usize + 5, 1);
        self.recents.scroll.set_offset(Point::default());
        self.recents.order.clear();
        self.recents.order = self.recents().iter().map(|job| job.id.clone()).collect();
    }

    pub(super) fn open_recents(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.recents_open() {
            self.reset_recents(window);
        }
        (self.recents.near, self.recents.pointing) = (true, None);
        (self.recents.open, self.recents.closed) = (Some(true), None);
        cx.notify();
    }

    pub(super) fn recents_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let open = self.recents_open();
        let closed = self.recents.closed;
        let slides = closed.is_some_and(|at| at.elapsed() < SLIDE);
        let list = (open || slides).then(|| {
            let groups = self.recent_groups().into_iter();
            let groups: Vec<_> = groups
                .map(|(place, jobs)| self.recent_group(place, jobs, cx))
                .collect();
            let scroll = &self.recents.scroll;
            let lines = v_flex()
                .id("recents-list")
                .size_full()
                .py_3()
                .gap_2()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .on_scroll(cx.listener(|this, _, _, cx| this.more_recents(cx)))
                .child(
                    div()
                        .px_4()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(to_user::GROUP_RECENT),
                )
                .children(groups);
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .w(px(WIDE))
                .border_l_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().popover)
                .when(open, |this| this.shadow_lg())
                .child(lines)
                .children(fades(scroll, cx.theme().popover).into_iter().flatten())
                .with_animation(
                    SharedString::from(format!("recents-{open}")),
                    Animation::new(SLIDE).with_easing(ease_out_quint()),
                    move |this, delta| {
                        let hidden = if open { 1. - delta } else { delta };
                        this.right(px(-(WIDE + 20.) * hidden))
                    },
                )
        });
        div()
            .id("recents")
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(px(if open { WIDE } else { EDGE }))
            .when(open, |this| this.occlude())
            .children(list)
            .into_any_element()
    }
}
