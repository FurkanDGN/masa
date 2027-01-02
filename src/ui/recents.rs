use super::{
    folds::{Folds, Part, ROW, Side},
    view::{INSET, RAIL_OPEN, fades, section},
    *,
};
use gpui_kit::{
    component::{ActiveTheme as _, v_flex},
    prelude::FluentBuilder as _,
};

const SLIDE: Duration = Duration::from_millis(220);
const SLIP: Duration = Duration::from_millis(110);
const EDGE: f32 = 24.;
const KEPT: usize = 1000;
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
    /// Fixed while open so that rows do not move under the pointer.
    order: Vec<String>,
    pub(super) folds: Folds,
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

    pub(super) fn recent_parts(&self, folds: &Folds) -> Vec<Part> {
        let mut parts: Vec<(String, Part)> = Vec::new();
        for job in self.recents() {
            let Some(project) = self.project_of(&job.id) else {
                continue;
            };
            let at = parts.iter().position(|(id, _)| *id == project);
            let at = at.unwrap_or_else(|| {
                let head = Row::Project(project.clone());
                parts.push((project.clone(), head.into()));
                parts.len() - 1
            });
            if folds.is_seen(&project) {
                parts[at].1.inside.push(Row::Job(job.id.clone()));
            }
        }
        parts.into_iter().map(|(_, part)| part).collect()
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
        let wide = if self.recents_open() { RAIL_OPEN } else { EDGE };
        let over = event.position.x >= window.viewport_size().width - px(wide);
        if self.recents.near == over {
            return;
        }
        self.recents.near = over;
        if over && !self.recents_open() {
            self.reset_recents();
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

    fn reset_recents(&mut self) {
        self.recents.folds.reset();
        self.recents.order.clear();
        self.recents.order = self.recents().iter().map(|job| job.id.clone()).collect();
    }

    pub(super) fn open_recents(&mut self, cx: &mut Context<Self>) {
        if !self.recents_open() {
            self.reset_recents();
        }
        (self.recents.near, self.recents.pointing) = (true, None);
        (self.recents.open, self.recents.closed) = (Some(true), None);
        cx.notify();
    }

    pub(super) fn recents_view(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let open = self.recents_open();
        let closed = self.recents.closed;
        let slides = closed.is_some_and(|at| at.elapsed() < SLIDE);
        let list = (open || slides).then(|| {
            let scroll = &self.recents.folds.scroll;
            let lines = self.lines(Side::Right, window, cx);
            let body = v_flex()
                .size_full()
                .py(px(INSET))
                .child(
                    div()
                        .h(px(ROW))
                        .pb_1()
                        .flex_shrink_0()
                        .child(section(to_user::GROUP_RECENT, cx)),
                )
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .child(
                            div()
                                .id("recents-list")
                                .size_full()
                                .overflow_y_scroll()
                                .track_scroll(scroll)
                                .on_scroll(
                                    cx.listener(|this, _, _, _| this.let_scroll(Side::Right)),
                                )
                                .children(lines),
                        )
                        .children(fades(scroll, cx.theme().sidebar).into_iter().flatten()),
                );
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .w(px(RAIL_OPEN))
                .border_l_1()
                .border_color(cx.theme().sidebar_border)
                .bg(cx.theme().sidebar)
                .when(open, |this| this.shadow_lg())
                .child(body)
                .with_animation(
                    SharedString::from(format!("recents-{open}")),
                    Animation::new(SLIDE).with_easing(ease_out_quint()),
                    move |this, delta| {
                        let hidden = if open { 1. - delta } else { delta };
                        this.right(px(-(RAIL_OPEN + 20.) * hidden))
                    },
                )
        });
        div()
            .id("recents")
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(px(if open { RAIL_OPEN } else { EDGE }))
            .when(open, |this| this.occlude())
            .children(list)
            .into_any_element()
    }
}
