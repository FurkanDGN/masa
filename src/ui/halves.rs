//! The window split in two: each half has its own area, chat and message box.
use super::*;
use gpui_kit::{
    assets::IconName as Lucide,
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    prelude::FluentBuilder as _,
};
use std::mem::swap;

/// Narrower than this, things are stacked instead of side by side.
pub(super) const NARROW: f32 = 640.;
/// The width of the button that splits the window.
pub(super) const SPLIT: f32 = 72.;

/// The half that is not in use. The one in use lives in the workspace itself; the two trade
/// places when the user turns to the other one, and for a moment while it is drawn.
pub(super) struct Half {
    area: String,
    pub(super) selected: Option<String>,
    whole_prompt: bool,
    shown_note: Option<(Note, Entity<TextViewState>)>,
    composer: Entity<TextareaState>,
    attached: Vec<PathBuf>,
    menu: Option<Menu>,
    desk_tab: Cell<Option<desk::Group>>,
    tab_places: desk::TabPlaces,
    tabs_left: Rc<Cell<f32>>,
    rows_scroll: ScrollHandle,
    desk_scroll: ScrollHandle,
    notice: Option<SharedString>,
    viewing: Option<usize>,
    open_card: Option<usize>,
    previous_card: Option<usize>,
    board_scroll: ScrollHandle,
    crew: Option<team::Crew>,
    prompt_shown: &'static str,
    writes_to: Option<String>,
    answers_post: Option<u64>,
    new_folder: Option<PathBuf>,
    new_in: Option<String>,
    new_draft: String,
    pub(super) new_picks: Option<Picks>,
    _writes: Subscription,
}

pub(super) fn message_box(
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> (Entity<TextareaState>, Subscription) {
    let composer = cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(1, 8)
            .submit_on_enter(true)
            .placeholder(to_user::PROMPT)
    });
    let writes = cx.subscribe_in(
        &composer,
        window,
        |this, _, event, window, cx| match event {
            InputEvent::PressEnter { shift: false, .. } => this.submit(window, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        },
    );
    (composer, writes)
}

impl Workspace {
    pub fn is_split(&self) -> bool {
        self.other.is_some()
    }

    /// Whether the right half is the one in use.
    pub fn is_on_the_right(&self) -> bool {
        self.other.is_some() && self.right
    }

    /// The chats on the screen; the one in use comes first.
    pub fn shown(&self) -> Vec<&str> {
        let other = self.other.as_ref().and_then(|half| half.selected.as_ref());
        let shown = self.selected.iter().chain(other);
        shown.map(String::as_str).collect()
    }

    pub(super) fn is_shown(&self, id: &str) -> bool {
        self.shown().contains(&id)
    }

    fn trade(&mut self) {
        let Some(mut half) = self.other.take() else {
            return;
        };
        let here = self.shelf.current().id.clone();
        let there = self.shelf.areas.iter().position(|a| a.id == half.area);
        self.shelf.area = there.unwrap_or(0);
        half.area = here;
        swap(&mut self.selected, &mut half.selected);
        swap(&mut self.whole_prompt, &mut half.whole_prompt);
        swap(&mut self.shown_note, &mut half.shown_note);
        swap(&mut self.composer, &mut half.composer);
        swap(&mut self.attached, &mut half.attached);
        swap(&mut self.menu, &mut half.menu);
        swap(&mut self.desk_tab, &mut half.desk_tab);
        swap(&mut self.tab_places, &mut half.tab_places);
        swap(&mut self.tabs_left, &mut half.tabs_left);
        swap(&mut self.rows_scroll, &mut half.rows_scroll);
        swap(&mut self.desk_scroll, &mut half.desk_scroll);
        swap(&mut self.notice, &mut half.notice);
        swap(&mut self.viewing, &mut half.viewing);
        swap(&mut self.open_card, &mut half.open_card);
        swap(&mut self.previous_card, &mut half.previous_card);
        swap(&mut self.board_scroll, &mut half.board_scroll);
        swap(&mut self.crew, &mut half.crew);
        swap(&mut self.prompt_shown, &mut half.prompt_shown);
        swap(&mut self.writes_to, &mut half.writes_to);
        swap(&mut self.answers_post, &mut half.answers_post);
        swap(&mut self.new_folder, &mut half.new_folder);
        swap(&mut self.new_in, &mut half.new_in);
        swap(&mut self.new_draft, &mut half.new_draft);
        swap(&mut self.new_picks, &mut half.new_picks);
        self.right = !self.right;
        self.other = Some(half);
    }

    /// Does something as if the other half were in use.
    pub(super) fn in_other<R>(&mut self, act: impl FnOnce(&mut Self) -> R) -> Option<R> {
        self.other.as_ref()?;
        self.trade();
        let done = act(self);
        self.trade();
        Some(done)
    }

    pub(super) fn turn_to_other(&mut self, cx: &mut Context<Self>) {
        if self.other.is_none() {
            return;
        }
        self.close_menu();
        self.stash_draft(cx);
        self.trade();
        self.refocus = true;
        self.mark_seen(cx);
        cx.notify();
    }

    pub(super) fn turn_to(&mut self, right: bool, cx: &mut Context<Self>) {
        if self.is_split() && self.right != right {
            self.turn_to_other(cx);
            // The click itself decides what gets the focus.
            self.refocus = false;
        }
    }

    pub(super) fn writes_elsewhere(&self, window: &Window, cx: &App) -> bool {
        let other = self.other.as_ref();
        other.is_some_and(|half| half.composer.focus_handle(cx).is_focused(window))
    }

    /// A chat opens in the half that shows it already, or else in the half of its area.
    pub(super) fn turn_to_half_of(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(half) = &self.other else {
            return;
        };
        if self.selected.as_deref() == Some(id) {
            return;
        }
        let area = self.job(id).and_then(|job| self.shelf.places().of(job));
        let area = area.map(|spot| &self.shelf.areas[spot.0].id);
        let elsewhere = area.is_some_and(|area| *area != self.shelf.current().id);
        if half.selected.as_deref() == Some(id) || (elsewhere && area == Some(&half.area)) {
            self.turn_to_other(cx);
        }
    }

    fn new_half(&self, area: usize, window: &mut Window, cx: &mut Context<Self>) -> Half {
        let (composer, writes) = message_box(window, cx);
        Half {
            area: self.shelf.areas[area].id.clone(),
            selected: None,
            whole_prompt: false,
            shown_note: None,
            composer,
            attached: Vec::new(),
            menu: None,
            desk_tab: Cell::default(),
            tab_places: Default::default(),
            tabs_left: Rc::default(),
            rows_scroll: ScrollHandle::new(),
            desk_scroll: ScrollHandle::new(),
            notice: None,
            viewing: None,
            open_card: None,
            previous_card: None,
            board_scroll: ScrollHandle::new(),
            crew: None,
            prompt_shown: to_user::PROMPT,
            writes_to: None,
            answers_post: None,
            new_folder: None,
            new_in: None,
            new_draft: String::new(),
            new_picks: None,
            _writes: writes,
        }
    }

    pub fn toggle_split(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page_is_open() {
            self.close_page(window, cx);
        }
        if self.is_split() {
            self.turn_to_other(cx);
            return self.close_half(window, cx);
        }
        let other = (self.shelf.area + 1) % self.shelf.areas.len();
        self.split_with(other, window, cx);
        self.save_shelf(cx);
    }

    fn split_with(&mut self, area: usize, window: &mut Window, cx: &mut Context<Self>) {
        (self.right, self.over_right) = (false, false);
        self.other = Some(self.new_half(area, window, cx));
        self.in_other(|this| this.start_in_area());
        self.refocus = true;
    }

    /// Splits the window again if it was split when the app was closed.
    pub(super) fn split_as_before(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some([left, right]) = self.shelf.halves.clone() else {
            return;
        };
        let at = |id: &str| self.shelf.areas.iter().position(|a| a.id == id);
        let (left, right) = (at(&left).unwrap_or(0), at(&right).unwrap_or(0));
        self.shelf.area = left;
        self.start_in_area();
        self.split_with(right, window, cx);
    }

    /// Closes the half in use; what was written there is kept.
    pub fn close_half(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.other.is_none() {
            return;
        }
        self.close_menu();
        match self.selected {
            None if !self.typed(cx).is_empty() => self.defer_message(window, cx),
            _ => self.stash_draft(cx),
        }
        self.trade();
        (self.other, self.right) = (None, false);
        self.refocus = true;
        self.mark_seen(cx);
        self.save_shelf(cx);
    }

    /// Kept in the shelf file, so the split comes back with the next start.
    pub(super) fn note_halves(&mut self) {
        let here = self.shelf.current().id.clone();
        self.shelf.halves = self.other.as_ref().map(|half| match self.right {
            true => [half.area.clone(), here],
            false => [here, half.area.clone()],
        });
    }

    pub fn show_area_here(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix == self.shelf.area || ix >= self.shelf.areas.len() {
            return;
        }
        self.stash_draft(cx);
        self.shelf.area = ix;
        self.select(None, window, cx);
        self.save_shelf(cx);
    }

    /// The helper lives in the left half only.
    pub(super) fn has_helper(&self) -> bool {
        !self.is_on_the_right()
    }

    pub(super) fn helper_is_seen(&self) -> bool {
        let left = match (&self.other, self.right) {
            (Some(half), true) => half.selected.as_deref(),
            _ => self.selected.as_deref(),
        };
        left.and_then(|id| self.job(id))
            .is_none_or(|job| job.turns.is_empty())
    }

    pub(super) fn mouse_is_over_other(&self) -> bool {
        self.is_split() && self.over_right != self.right
    }

    pub(super) fn halves_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let used = self.right;
        let draw = |this: &mut Self, right: bool, window: &mut Window, cx: &mut Context<Self>| {
            if right == used {
                return this.half_view(true, window, cx);
            }
            let other = this.in_other(|this| this.half_view(false, window, cx));
            other.unwrap_or_else(|| div().into_any_element())
        };
        let left = draw(self, false, window, cx);
        let right = draw(self, true, window, cx);
        let halves = [left, right].into_iter().enumerate().map(|(ix, view)| {
            let right = ix == 1;
            div()
                .id(("half", ix))
                .debug_selector(move || format!("half-{ix}"))
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .when(right, |this| {
                    this.border_l_1().border_color(cx.theme().border)
                })
                .capture_any_mouse_down(cx.listener(move |this, _, _, cx| this.turn_to(right, cx)))
                .on_hover(cx.listener(move |this, over: &bool, _, _| {
                    if *over {
                        this.over_right = right;
                    }
                }))
                .child(view)
        });
        let halves: Vec<_> = halves.collect();
        h_flex().size_full().items_start().children(halves)
    }

    fn half_view(&mut self, used: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.in_use = used;
        let view = self.chat_view(window, cx).into_any_element();
        self.in_use = true;
        view
    }

    /// The name of each area, to choose what this half shows.
    pub(super) fn half_tabs(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if !self.is_split() {
            return None;
        }
        let areas = self.shelf.areas.iter().enumerate();
        let tabs = areas.map(|(ix, area)| {
            let here = ix == self.shelf.area;
            let name = area.name.clone();
            div()
                .debug_selector(move || format!("half-area-{ix}"))
                .child(
                    Button::new(("half-area", ix))
                        .ghost()
                        .small()
                        .label(name)
                        .selected(here)
                        .when(!here, |this| this.text_color(cx.theme().muted_foreground))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.show_area_here(ix, window, cx)
                        })),
                )
        });
        let tabs: Vec<_> = tabs.collect();
        Some(
            h_flex()
                .id("half-areas")
                .min_w_0()
                .gap_1()
                .overflow_x_scroll()
                .children(tabs),
        )
    }

    pub(super) fn split_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let split = Button::new("split")
            .ghost()
            .small()
            .w(px(SPLIT))
            .icon(Lucide::Columns2)
            .label(to_user::SPLIT_SHORT)
            .tooltip(to_user::SPLIT)
            .on_click(cx.listener(|this, _, window, cx| this.toggle_split(window, cx)));
        div().debug_selector(|| "split".into()).child(split)
    }

    pub(super) fn close_half_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let side = usize::from(self.right);
        let close = Button::new("close-half")
            .ghost()
            .small()
            .icon(Lucide::X)
            .tooltip(to_user::CLOSE_HALF)
            .on_click(cx.listener(|this, _, window, cx| this.close_half(window, cx)));
        div()
            .debug_selector(move || format!("close-half-{side}"))
            .child(close)
    }

    /// The home of a half without the helper.
    pub(super) fn half_summary(&self) -> impl IntoElement + use<> {
        v_flex()
            .w_full()
            .h(px(desk::HELPER))
            .justify_center()
            .flex_shrink_0()
            .text_xl()
            .font_weight(FontWeight::MEDIUM)
            .child(self.summary())
    }
}
