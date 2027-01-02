use super::*;
use super::{
    folds::{ROW, Side},
    glide::glide,
    scroll::{page_scrolls, scroll_box},
    unfold::unfold,
};
use crate::attach;
use crate::model::Tool;
use crate::shown::{self, Lines, Told};
use crate::texts::to_user;
use crate::trace::{self, End, Ink, Ran};
use gpui_kit::{
    assets::IconName as Lucide,
    base::SelectableText,
    component::{
        ActiveTheme as _, Disableable as _, Icon, IconName, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, Textarea},
        menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
        text::TextView,
        tooltip::Tooltip,
        v_flex,
    },
    prelude::FluentBuilder as _,
};
use std::{rc::Rc, time::Duration};

/// The width of the button that starts a chat in a project.
const NEW_HERE: f32 = 30.;
const NARROW: f32 = 930.;
const PARK_WIDE: f32 = 72.;
const ENTER: Duration = Duration::from_millis(180);
const RAIL: f32 = 68.;
const RAIL_BUTTON: f32 = 46.;
pub(super) const RAIL_OPEN: f32 = 290.;
const INDENT: f32 = 42.;
const OUTDENT: f32 = 18.;
pub(super) const INSET: f32 = 8.;
const SLIDE: Duration = Duration::from_millis(260);
const FADE: f32 = 56.;
pub(super) const AT_END: f32 = 12.;
const SETTLE: Duration = Duration::from_millis(700);
const NAME_WAIT: Duration = Duration::from_millis(300);
const BREATH: Duration = Duration::from_millis(1800);
const BREATH_STEP: Duration = Duration::from_millis(100);

pub(super) fn rail_order<'a>(jobs: &'a [Job], query: &str, trash: bool) -> Vec<&'a Job> {
    let query = Query::new(query);
    let mut order: Vec<_> = jobs
        .iter()
        .filter(|j| j.under.is_none() && j.trashed_at.is_some() == trash)
        .filter(|j| query.is_in(&j.title))
        .collect();
    order.sort_by_key(|j| match (j.waiting(), j.is_parked()) {
        (Some(waiting), _) => (0, Some(waiting)),
        (None, false) => (1, None),
        (None, true) => (2, None),
    });
    order
}

fn only_background_left(answer: &Answer) -> bool {
    let quiet = answer.steps.iter().all(|s| s.behind || !s.running);
    let spoke = answer
        .steps
        .last()
        .is_some_and(|s| answer.text.len() > s.at);
    answer.works_behind() && quiet && spoke
}

pub(super) fn busy_with(answer: &Answer) -> &'static str {
    let step = answer.steps.last().filter(|s| answer.text.len() <= s.at);
    match step.and_then(|step| step.tool) {
        Some(Tool::Think) => to_user::THINKING,
        Some(_) if step.is_some_and(|step| step.running) => to_user::WORKING,
        _ if step.is_some() || answer.text.is_empty() => to_user::THINKING,
        _ => to_user::WRITING,
    }
}

pub(super) fn doing(job: &Job) -> String {
    match (job.waiting(), job.working()) {
        (Some(Waiting::Asking), _) => to_user::ASKING.into(),
        (Some(Waiting::Failed), _) => to_user::FAILED.into(),
        (Some(Waiting::Finished), _) => to_user::FINISHED.into(),
        (None, Some(answer)) => {
            if only_background_left(answer) {
                return to_user::WAITS_FOR_COMMAND.into();
            }
            let step = answer.steps.last().filter(|s| answer.text.len() <= s.at);
            match step.and_then(|s| Some((s.tool?, s))) {
                Some((Tool::Think, _)) => to_user::THINKING.into(),
                Some((tool, step)) => to_user::step(tool, &step.what, step.running),
                None if answer.text.is_empty() => to_user::THINKING.into(),
                None => to_user::WRITING.into(),
            }
        }
        (None, None) if job.busy => to_user::WORKING.into(),
        (None, None) => String::new(),
    }
}

pub(super) fn last_words(job: &Job) -> String {
    let answers = job.turns.last().into_iter().flat_map(|t| &t.answers);
    let mut ends = answers.map(|answer| {
        if let Some(error) = &answer.error {
            return error.clone();
        }
        let mut words = String::new();
        for part in crate::figure::split(answer.last_words(), false) {
            if let crate::figure::Part::Text(text) = part {
                words.push_str(text);
            }
        }
        let parts: Vec<_> = words.trim().split("\n\n").collect();
        parts[parts.len().saturating_sub(3)..].join("\n\n")
    });
    ends.find(|end| !end.is_empty()).unwrap_or_default()
}

pub(super) fn provider_rgb(provider: Provider) -> u32 {
    match provider {
        Provider::Claude => 0xD97757,
        Provider::Chatgpt => 0x10A37F,
        Provider::Gemini => 0x4C8DF6,
    }
}

pub(super) fn provider_color(provider: Provider) -> Hsla {
    rgb(provider_rgb(provider)).into()
}

fn attachment(id: &str, file: &std::path::Path, cx: &App) -> Stateful<Div> {
    let name = attach::name(file);
    let open = file.to_path_buf();
    div()
        .id(SharedString::from(format!("{id}-{}", file.display())))
        .role(Role::Button)
        .aria_label(name.clone())
        .flex_shrink_0()
        .h(px(56.))
        .rounded(cx.theme().radius)
        .overflow_hidden()
        .border_1()
        .border_color(cx.theme().border)
        .cursor_pointer()
        .hover(|this| this.border_color(cx.theme().muted_foreground))
        .map(|this| match attach::is_shown(file) {
            true => this.w(px(72.)).child(
                img(file.to_path_buf())
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            ),
            false => this.max_w(px(220.)).child(
                h_flex()
                    .size_full()
                    .px_3()
                    .gap_2()
                    .text_sm()
                    .child(Icon::new(IconName::FileText).small())
                    .child(div().min_w_0().truncate().child(name)),
            ),
        })
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            cx.open_with_system(&open)
        })
}

fn attachments(id: &str, files: &[PathBuf], cx: &App) -> Option<Div> {
    let shown = files.iter().map(|file| attachment(id, file, cx));
    (!files.is_empty()).then(|| h_flex().flex_wrap().gap_2().children(shown))
}

pub(super) fn turning_arrow(
    id: String,
    open: bool,
    sized: impl Fn(Icon) -> Icon + 'static,
) -> impl IntoElement {
    glide(
        SharedString::from(id),
        f32::from(open),
        unfold::FOLD,
        move |turn| {
            let arrow = sized(Icon::new(IconName::ChevronRight));
            arrow.rotate(radians(turn * std::f32::consts::FRAC_PI_2))
        },
    )
}

pub(super) fn words(id: String, text: impl Into<SharedString>) -> SelectableText {
    SelectableText::new(SharedString::from(id), text).in_paint_order()
}

fn command_view(id: String, command: &str, cx: &App) -> SelectableText {
    let command = trace::tidy(command);
    let theme = cx.theme();
    let inks = trace::inks(&command).into_iter().map(|(range, ink)| {
        let color = match ink {
            Ink::Name => theme.cyan,
            Ink::Word => theme.magenta,
            Ink::Text => theme.yellow,
            Ink::Set => theme.muted_foreground,
            Ink::Remark => theme.muted_foreground,
        };
        (range, HighlightStyle::color(color))
    });
    let inks: Vec<_> = inks.collect();
    words(id, command).highlights(inks)
}

pub(super) fn output_view(id: String, output: &str, cx: &App) -> Div {
    let told = shown::told(output).into_iter().enumerate();
    let told = told.map(|(ix, told)| {
        let id = format!("{id}-{ix}");
        match told {
            Told::Text(text) => text_output_view(id, &text),
            Told::Fields(value) => fields::fields_view(&id, &value, cx),
            Told::Record(value) => fields::record_view(&id, &value, cx),
            Told::Cut(rest) => v_flex()
                .pt_2()
                .gap_1()
                .child(fields::title(to_user::REST_IS_CUT, cx))
                .child(text_output_view(id, &rest)),
        }
    });
    v_flex().w_full().gap_1().children(told)
}

fn text_output_view(id: String, output: &str) -> Div {
    let parts = shown::parts(output).into_iter().enumerate();
    let parts = parts.map(|(ix, (table, text))| {
        let id = format!("{id}-{ix}");
        let text = words(id.clone(), text);
        match table {
            false => text.into_any_element(),
            true => h_flex()
                .id(SharedString::from(format!("table-{id}")))
                .w_full()
                .overflow_x_scroll()
                .restrict_scroll_to_axis()
                .whitespace_nowrap()
                .child(div().flex_shrink_0().child(text))
                .into_any_element(),
        }
    });
    v_flex().w_full().children(parts)
}

fn written_view(id: &str, detail: &str, running: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let name = |file: &str| {
        let file = words(format!("file-{id}"), to_user::path(file));
        div().text_color(theme.muted_foreground).child(file)
    };
    let Some((file, blocks)) = shown::change(detail) else {
        let (file, text) = detail.split_once("\n\n").unwrap_or((detail, ""));
        let text = match text {
            "" if running => None,
            "" => Some(to_user::CHANGE_NOT_KNOWN),
            text => Some(text),
        };
        let text = text.map(|text| words(format!("text-{id}"), text.to_string()));
        return v_flex().gap_2().child(name(file)).children(text);
    };
    let blocks = blocks.into_iter().enumerate().map(|(ix, (side, text))| {
        let color = match side {
            shown::Side::Same => transparent_black(),
            shown::Side::Gone => theme.danger,
            shown::Side::New => provider_color(Provider::Chatgpt),
        };
        div()
            .flex_shrink_0()
            .w_full()
            .px_2()
            .py_0p5()
            .border_l_2()
            .border_color(color)
            .bg(color.opacity(color.a * 0.14))
            .when(side != shown::Side::New, |this| {
                this.text_color(theme.muted_foreground)
            })
            .child(words(format!("lines-{id}-{ix}"), text))
    });
    let blocks = v_flex().w_full().children(blocks);
    v_flex().gap_2().child(name(file)).child(blocks)
}

fn lines_view(lines: Lines, cx: &App) -> Div {
    let side = |sign: &str, count: usize, color: Hsla| {
        let text = format!("{sign}{count}");
        (count > 0).then(|| div().text_color(color).child(text))
    };
    let row = h_flex().flex_shrink_0().gap_1().text_xs();
    match lines {
        Lines::Changed { new, gone } => row
            .children(side("+", new, provider_color(Provider::Chatgpt)))
            .children(side("−", gone, cx.theme().danger)),
        Lines::Whole(count) => row
            .text_color(cx.theme().muted_foreground)
            .child(to_user::lines(count)),
    }
}

fn chain_view(id: &str, chain: Vec<Ran>, rest: String, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    let steps =
        chain.into_iter().enumerate().map(|(ix, ran)| {
            let (icon, color) = match ran.end {
                End::Done if !ran.hidden => (IconName::Check, provider_color(Provider::Chatgpt)),
                End::Done => (IconName::TriangleAlert, cx.theme().warning),
                End::Failed(_) => (IconName::CircleX, cx.theme().danger),
                End::Skipped | End::Last | End::Unknown => (IconName::Minus, muted),
            };
            let ran_at_all = !matches!(ran.end, End::Skipped);
            let color_of_text = if ran_at_all {
                cx.theme().foreground
            } else {
                muted
            };
            let note = to_user::chain_step(ran.end, ran.seconds, ran.hidden);
            let failed = matches!(ran.end, End::Failed(_));
            let danger = cx.theme().danger;
            let line =
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(Icon::new(icon).xsmall().text_color(color).mt_0p5())
                    .child(div().flex_1().min_w_0().text_color(color_of_text).child(
                        match ran_at_all {
                            true => command_view(format!("chain-{id}-{ix}"), &ran.text, cx),
                            false => words(format!("chain-{id}-{ix}"), trace::tidy(&ran.text)),
                        },
                    ))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_color(if failed { danger } else { muted })
                            .child(note),
                    );
            let told = ran.output.is_empty() || shown::says_itself(&ran.text, &ran.output);
            let output = (!told).then(|| {
                let output = output_view(format!("gave-{id}-{ix}"), &ran.output, cx);
                div().pl_5().child(output)
            });
            v_flex()
                .flex_shrink_0()
                .gap_1()
                .px_2()
                .py_1()
                .rounded(cx.theme().radius)
                .when(failed, |this| {
                    this.bg(danger.opacity(0.12))
                        .text_color(cx.theme().foreground)
                })
                .child(line)
                .children(output)
        });
    let rest = to_user::step_output(&rest);
    let rest = (!rest.is_empty()).then(|| output_view(format!("rest-{id}"), &rest, cx).px_2());
    v_flex().gap_1().children(steps).children(rest)
}

fn said(id: &str, text: &str, hint: Option<&'static str>, cx: &App) -> AnyElement {
    let (text, files) = attach::split(text);
    let bubble = v_flex()
        .max_w(relative(0.8))
        .px_3()
        .py_2()
        .rounded(cx.theme().radius * 1.5)
        .bg(cx.theme().foreground.opacity(0.1))
        .gap_2()
        .when(!text.is_empty(), |this| {
            let text = words(format!("words-{id}"), text.to_string());
            let text = v_flex().max_h(px(320.)).child(text);
            this.child(scroll_box(SharedString::from(format!("said-{id}")), text))
        })
        .children(attachments(id, &files, cx))
        .children(hint.map(|hint| {
            let hint = div().text_xs().child(hint);
            hint.text_color(cx.theme().muted_foreground)
        }));
    h_flex()
        .w_full()
        .flex_shrink_0()
        .justify_end()
        .child(bubble)
        .into_any_element()
}

fn picture_id(((job, turn, answer), ix): &DrawingKey) -> String {
    format!("{job}-{turn}-{answer}-{ix}")
}

fn control(
    id: String,
    icon: IconName,
    label: &'static str,
    height: f32,
    cx: &App,
) -> Stateful<Div> {
    let ink = cx.theme().foreground;
    h_flex()
        .id(SharedString::from(id))
        .role(Role::Button)
        .aria_label(label)
        .flex_shrink_0()
        .size(px(height))
        .justify_center()
        .rounded(cx.theme().radius)
        .bg(ink.opacity(0.08))
        .hover(|this| this.bg(ink.opacity(0.2)))
        .cursor_pointer()
        .child(Icon::new(icon))
}

pub(super) fn stop_button(id: &'static str, cx: &App) -> Stateful<Div> {
    let ink = cx.theme().foreground;
    let square = div().size(px(9.)).flex_shrink_0().rounded(px(2.));
    h_flex()
        .id(id)
        .debug_selector(move || id.into())
        .role(Role::Button)
        .aria_label(to_user::STOP)
        .flex_shrink_0()
        .h(px(24.))
        .px_2p5()
        .gap_2()
        .rounded(cx.theme().radius)
        .bg(ink.opacity(0.08))
        .hover(|this| this.bg(ink.opacity(0.16)))
        .active(|this| this.bg(ink.opacity(0.24)))
        .cursor_pointer()
        .text_sm()
        .child(square.bg(cx.theme().danger))
        .child(to_user::STOP)
        .tooltip(|window, cx| Tooltip::new("Esc").build(window, cx))
}

pub(super) fn dot(color: Hsla) -> Div {
    div().size_2().flex_shrink_0().rounded_full().bg(color)
}

/// Clock based so that all dots share the same repaint.
#[derive(IntoElement)]
struct Breathing {
    id: ElementId,
    color: Hsla,
}

pub(super) fn breathing_dot(id: impl Into<ElementId>, color: Hsla) -> impl IntoElement {
    let id = id.into();
    Breathing { id, color }
}

impl RenderOnce for Breathing {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if cx.reduce_motion() {
            return dot(self.color);
        }
        let now = Duration::from_millis(now_millis());
        let since = |every: Duration| (now.as_millis() % every.as_millis()) as f32;
        let along = since(BREATH) / BREATH.as_millis() as f32;
        let next = window.use_keyed_state((self.id, "next"), cx, |_, _| None::<Task<()>>);
        if next.read(cx).is_none() {
            let left = BREATH_STEP - Duration::from_millis(since(BREATH_STEP) as u64);
            next.update(cx, |next, cx| {
                *next = Some(cx.spawn(async move |next, cx| {
                    cx.background_executor().timer(left).await;
                    next.update(cx, |next, cx| {
                        *next = None;
                        cx.notify();
                    })
                    .ok();
                }));
            });
        }
        dot(self.color).opacity(1. - bounce(ease_in_out)(along) * 0.65)
    }
}

fn drop_tile(name: &'static str, color: Hsla, action: &'static str) -> Stateful<Div> {
    v_flex()
        .id(name)
        .aria_label(format!("{name} {action}"))
        .flex_1()
        .h(px(88.))
        .items_center()
        .justify_center()
        .rounded(px(14.))
        .border_2()
        .border_dashed()
        .border_color(color.opacity(0.6))
        .bg(color.opacity(0.08))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
        .child(div().text_sm().child(action))
        .drag_over::<CardDrag>(move |this, _, _, _| {
            this.bg(color.opacity(0.35)).border_color(color)
        })
}

pub(super) fn menu_row(id: impl Into<ElementId>, name: &str, cx: &App) -> Stateful<Div> {
    h_flex()
        .id(id)
        .role(Role::Button)
        .aria_label(name.to_string())
        .flex_shrink_0()
        .h(px(28.))
        .px_2()
        .gap_2()
        .rounded(cx.theme().radius)
        .cursor_pointer()
        .hover(|this| this.bg(cx.theme().foreground.opacity(0.08)))
}

pub(super) fn section(name: &'static str, cx: &App) -> AnyElement {
    h_flex()
        .size_full()
        .items_end()
        .pb_1()
        .pl(px(OUTDENT))
        .text_xs()
        .text_color(cx.theme().muted_foreground.opacity(0.7))
        .child(name)
        .into_any_element()
}

fn folder_name(path: &std::path::Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn held_label(name: SharedString, cx: &App) -> Div {
    div()
        .max_w(px(260.))
        .px_4()
        .py_3()
        .rounded(cx.theme().radius * 2.)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .text_color(cx.theme().foreground)
        .text_sm()
        .shadow_lg()
        .truncate()
        .child(name)
}

impl Render for RowDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        held_label(self.name.clone(), cx)
    }
}

impl Render for AreaDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        held_label(self.name.clone(), cx)
    }
}

impl Render for CardDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let color = provider_color(self.provider);
        h_flex()
            .gap_2()
            .px_4()
            .py_3()
            .rounded(cx.theme().radius * 2.)
            .border_2()
            .border_color(color)
            .bg(cx.theme().popover)
            .text_color(cx.theme().foreground)
            .text_sm()
            .shadow_lg()
            .child(dot(color))
            .child(to_user::answer_of(self.provider))
    }
}

#[derive(Clone, Copy)]
struct CardState {
    single: bool,
    open: bool,
    narrow: bool,
    can_ask: bool,
}

fn pin_icon() -> Icon {
    Icon::empty().data(include_bytes!("../../assets/pin.svg"))
}

pub(super) fn whole_name(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    whole: impl Into<SharedString>,
    covered: f32,
) -> Stateful<Div> {
    let whole = whole.into();
    let text = StyledText::new(name);
    let shown = text.layout().clone();
    div()
        .id(id)
        .min_w_0()
        .truncate()
        .child(text)
        .tooltip_show_delay(NAME_WAIT)
        .tooltip(move |window, cx| {
            let end = shown.position_for_index(shown.len());
            let free = shown.bounds().right() - px(covered);
            if shown.text() == *whole && end.is_none_or(|end| end.x <= free) {
                return cx.new(|_| EmptyView).into();
            }
            let whole = whole.clone();
            Tooltip::element(move |_, _| {
                div()
                    .debug_selector(|| "whole-name".into())
                    .max_w(px(420.))
                    .whitespace_normal()
                    .child(whole.clone())
            })
            .build(window, cx)
        })
}

pub(super) fn fades(scroll: &ScrollHandle, ground: Hsla) -> [Option<Div>; 2] {
    let above = -scroll.offset().y;
    let below = scroll.max_offset().y - above;
    let fade = |angle: f32| {
        let (full, none) = (ground, ground.opacity(0.));
        let from = linear_color_stop(full, 0.);
        let fade = linear_gradient(angle, from, linear_color_stop(none, 1.));
        div().absolute().left_0().w_full().h(px(FADE)).bg(fade)
    };
    [
        (above > px(1.)).then(|| fade(180.).top_0()),
        (below > px(1.)).then(|| fade(0.).bottom_0()),
    ]
}

fn pin_mark(color: Hsla) -> Div {
    div().pr_4().child(pin_icon().xsmall().text_color(color))
}

type RowMenu = Rc<dyn Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;

impl Workspace {
    fn rail(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.rail_is_out();
        let on_stage = !self.page_is_open() && self.helper_is_seen();
        let trash = self.show_trash;
        let lines = self.lines(Side::Left, window, cx);
        let naming = self.naming.is_some();
        let danger = cx.theme().danger;
        v_flex()
            .id("rail")
            // Opening between mouse down and up would swallow the click.
            .capture_any_mouse_down(cx.listener(move |this, _, _, _| {
                this.rail_waits = None;
                this.rail_open |= open;
            }))
            .py_2()
            .absolute()
            .top_0()
            .left_0()
            .h_full()
            .overflow_hidden()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .when(open, |this| this.shadow_lg())
            .occlude()
            .on_mouse_move(cx.listener(|this, event, _, cx| this.mouse_over_rail(true, event, cx)))
            .child(
                self.rail_button(
                    "new-job",
                    IconName::Plus,
                    (to_user::NEW_SHORT, to_user::NEW_JOB),
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| this.new_job(window, cx))),
            )
            .child(
                self.rail_button(
                    "search",
                    IconName::Search,
                    (to_user::FIND, to_user::FIND),
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| this.find_job(window, cx))),
            )
            .child(
                h_flex()
                    .w(px(RAIL_OPEN))
                    .h(px(RAIL_BUTTON))
                    .flex_shrink_0()
                    .px(px(INSET))
                    .when(open && trash, |this| this.child(self.way_back(cx)))
                    .when(open && !trash, |this| this.child(self.area_switch(cx))),
            )
            .child(
                div()
                    .id("list")
                    .relative()
                    .track_focus(&self.rail_focus)
                    .when(!naming, |this| this.key_context("RailList"))
                    .w(px(RAIL_OPEN))
                    .flex_1()
                    .min_h_0()
                    .my_1()
                    .when(open && lines.is_empty(), |this| {
                        let empty = div().px(px(OUTDENT)).py_2().text_sm();
                        let muted = cx.theme().muted_foreground;
                        this.child(empty.text_color(muted).child(to_user::TRASH_EMPTY))
                    })
                    .child(
                        div()
                            .id("jobs")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.rail_folds.scroll)
                            .on_scroll(cx.listener(|this, _, _, _| this.let_scroll(Side::Left)))
                            .children(lines),
                    )
                    .children(
                        fades(&self.rail_folds.scroll, cx.theme().sidebar)
                            .into_iter()
                            .flatten(),
                    )
                    .on_drag_move(cx.listener(|this, event: &DragMoveEvent<RowDrag>, _, cx| {
                        this.scroll_while_dragging(event, cx)
                    }))
                    .on_drop(cx.listener(|this, drag: &RowDrag, _, cx| {
                        if !this.show_trash {
                            this.drop_on(drag.row.clone(), None, cx)
                        }
                    })),
            )
            .when(!on_stage, |this| {
                this.child(
                    h_flex()
                        .id("helper")
                        .role(Role::Button)
                        .aria_label(to_user::HELPER)
                        .w(px(RAIL_OPEN))
                        .h(px(48.))
                        .flex_shrink_0()
                        .cursor_pointer()
                        .text_sm()
                        .hover(|this| this.bg(cx.theme().sidebar_accent))
                        .child(
                            v_flex()
                                .w(px(RAIL))
                                .items_center()
                                .relative()
                                .children(self.still.clone().map(|image| img(image).size(px(32.))))
                                .when(!open, |this| {
                                    let name = div().text_size(px(11.)).line_height(px(13.));
                                    let muted = cx.theme().muted_foreground;
                                    this.child(name.text_color(muted).child(to_user::HELPER))
                                })
                                .when(self.has_question(), |this| {
                                    let mark = dot(cx.theme().warning);
                                    this.child(div().absolute().top_1().right(px(6.)).child(mark))
                                }),
                        )
                        .child(div().flex_1().child(match self.mood() {
                            _ if self.has_question() => to_user::HAS_A_QUESTION,
                            Mood::Thinking if self.looking => to_user::LOOKING_FOR_YOU,
                            _ => to_user::WHAT_DID_I_FORGET,
                        }))
                        .on_click(cx.listener(|this, _, window, cx| this.ask_helper(window, cx))),
                )
            })
            .when(open, |this| {
                this.child(
                    self.rail_button(
                        "trash",
                        Icon::empty().data(include_bytes!("../../assets/trash.svg")),
                        (to_user::TRASH_SHORT, to_user::TRASH),
                        cx,
                    )
                    .when(trash, |this| this.bg(cx.theme().sidebar_accent))
                    .on_click(cx.listener(|this, _, window, cx| match this.show_trash {
                        true => this.leave_trash(cx),
                        false => this.open_trash(window, cx),
                    }))
                    .drag_over::<RowDrag>(move |this, _, _, _| {
                        this.bg(danger.opacity(0.35)).text_color(danger)
                    })
                    .on_drop(cx.listener(
                        |this, drag: &RowDrag, window, cx| match &drag.row {
                            Row::Job(id) => this.trash(id, window, cx),
                            Row::Project(id) => this.remove_project(id, cx),
                            _ => {}
                        },
                    )),
                )
            })
            .when(self.settings.vault.is_some(), |this| {
                this.child(
                    self.rail_button(
                        "notes",
                        Icon::empty().data(include_bytes!("../../assets/beyin.svg")),
                        (to_user::NOTES, to_user::NOTES),
                        cx,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.open_notes(None, window, cx))),
                )
            })
            .child(
                self.rail_button(
                    "settings",
                    IconName::Settings,
                    (to_user::SETTINGS, to_user::SETTINGS),
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| this.open_settings(window, cx))),
            )
            .with_animation(
                if open { "rail-open" } else { "rail-closed" },
                Animation::new(ENTER).with_easing(ease_out_quint()),
                move |this, delta| {
                    let (from, to) = if open {
                        (RAIL, RAIL_OPEN)
                    } else {
                        (RAIL_OPEN, RAIL)
                    };
                    this.w(px(from + (to - from) * delta))
                },
            )
    }

    /// GPUI hover ends on mouse down, which would close the rail during a click or drag.
    fn mouse_over_rail(&mut self, over: bool, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let free = event.pressed_button.is_none() && !cx.has_active_drag();
        if !free {
            return;
        }
        if !over || self.rail_open {
            self.rail_waits = None;
            if self.rail_open != over {
                self.rail_open = over;
                cx.notify();
            }
            return;
        }
        if self.rail_waits.is_none() {
            let rest = Duration::from_millis(self.settings.side_after);
            self.rail_waits = Some(cx.spawn(async move |this, cx| {
                if !rest.is_zero() {
                    cx.background_executor().timer(rest).await;
                }
                this.update(cx, |this, cx| {
                    this.rail_waits = None;
                    if !this.navigating {
                        this.rail_folds.reset();
                        this.show_trash = false;
                    }
                    this.rail_open = true;
                    cx.notify();
                })
                .ok();
            }));
        }
    }

    pub(super) fn mouse_left(&mut self, cx: &mut Context<Self>) {
        if cx.has_active_drag() {
            return;
        }
        self.rail_waits = None;
        self.rail_open = false;
        self.recents.pointer_left();
        self.peeking = self.peeking.map(|_| false);
        self.close_menu();
        cx.notify();
    }

    pub fn settings_are_open(&self) -> bool {
        self.settings_page.is_some()
    }

    pub(super) fn rail_is_out(&self) -> bool {
        self.rail_open || self.navigating
    }

    pub fn rail_is_open(&self) -> bool {
        self.rail_open
    }

    fn rail_icon(&self, icon: impl Into<Icon>, short: &'static str, cx: &App) -> Div {
        let open = self.rail_is_out();
        v_flex()
            .w(px(RAIL))
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .child(icon.into())
            .when(!open, |this| {
                let name = div().text_size(px(11.)).line_height(px(13.));
                this.child(name.text_color(cx.theme().muted_foreground).child(short))
            })
    }

    fn rail_button(
        &self,
        id: &'static str,
        icon: impl Into<Icon>,
        (short, label): (&'static str, &'static str),
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        h_flex()
            .id(id)
            .debug_selector(move || format!("rail-{id}"))
            .role(Role::Button)
            .aria_label(label)
            .w(px(RAIL_OPEN))
            .h(px(RAIL_BUTTON))
            .flex_shrink_0()
            .cursor_pointer()
            .text_sm()
            .hover(|this| this.bg(cx.theme().sidebar_accent))
            .child(self.rail_icon(icon, short, cx))
            .child(div().flex_1().child(label))
    }

    fn way_back(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .id("leave-trash")
            .debug_selector(|| "leave-trash".into())
            .role(Role::Button)
            .aria_label(to_user::BACK_TO_JOBS)
            .w_full()
            .h(px(ROW))
            .px(px(OUTDENT - INSET))
            .gap_2()
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .text_sm()
            .bg(cx.theme().sidebar_accent)
            .child(Icon::new(IconName::ArrowLeft).small())
            .child(to_user::BACK_TO_JOBS)
            .on_click(cx.listener(|this, _, _, cx| this.leave_trash(cx)))
    }

    fn leave_trash(&mut self, cx: &mut Context<Self>) {
        self.show_trash = false;
        self.cursor = None;
        self.rail_folds.reset();
        cx.notify();
    }

    fn area_menu(&self, id: &str, cx: &mut Context<Self>) -> RowMenu {
        let (masa, id) = (cx.entity(), id.to_string());
        Rc::new(move |menu, _, _| {
            let (named, added, id) = (masa.clone(), masa.clone(), id.clone());
            // Deferred: the closing menu restores the previous focus.
            let rename = PopupMenuItem::new(to_user::RENAME).on_click(move |_, window, cx| {
                let (masa, id) = (named.clone(), id.clone());
                window.defer(cx, move |window, cx| {
                    masa.update(cx, |this, cx| this.rename(Naming::Area(id), window, cx))
                });
            });
            let add = PopupMenuItem::new(to_user::NEW_AREA).on_click(move |_, window, cx| {
                let masa = added.clone();
                window.defer(cx, move |window, cx| {
                    masa.update(cx, |this, cx| this.new_area(window, cx))
                });
            });
            menu.item(rename).item(add)
        })
    }

    fn area_switch(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let places = self.shelf.places();
        let listed = self.jobs.iter().filter(|j| j.is_listed());
        let waiting = listed.filter(|j| j.waiting().is_some());
        let waiting: HashSet<usize> = waiting.filter_map(|j| Some(places.of(j)?.0)).collect();
        let accent = cx.theme().primary;
        let wide = (RAIL_OPEN - 2. * INSET) / self.shelf.areas.len() as f32;
        let mut areas: Vec<AnyElement> = Vec::new();
        for (ix, area) in self.shelf.areas.iter().enumerate() {
            let here = ix == self.shelf.area;
            if self.naming == Some(Naming::Area(area.id.clone())) {
                let name = div().w(px(wide)).px_1().flex_shrink_0();
                let name = name.child(Input::new(&self.name).small());
                areas.push(name.into_any_element());
                continue;
            }
            let (id, onto) = (area.id.clone(), area.id.clone());
            let drag = AreaDrag {
                id: area.id.clone(),
                name: area.name.clone().into(),
            };
            let menu = self.area_menu(&area.id, cx);
            let part = h_flex()
                .id(SharedString::from(format!("area-{}", area.id)))
                .debug_selector(move || format!("area-{ix}"))
                .role(Role::Tab)
                .aria_label(area.name.clone())
                .aria_selected(here)
                .w(px(wide))
                .h_full()
                .flex_shrink_0()
                .px_2()
                .gap_2()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .text_sm()
                .when(!here, |this| {
                    this.text_color(cx.theme().foreground.opacity(0.7))
                })
                .hover(|this| this.text_color(cx.theme().foreground))
                .child(div().min_w_0().truncate().child(area.name.clone()))
                .when(!here && waiting.contains(&ix), |this| {
                    this.child(dot(cx.theme().warning))
                        .tooltip(|window, cx| Tooltip::new(to_user::UNREAD_HERE).build(window, cx))
                })
                .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
                .drag_over::<RowDrag>(move |this, _, _, _| this.bg(accent.opacity(0.35)))
                .drag_over::<AreaDrag>(move |this, _, _, _| this.bg(accent.opacity(0.35)))
                .on_drag_move(
                    cx.listener(move |this, event: &DragMoveEvent<RowDrag>, _, cx| {
                        if event.bounds.contains(&event.event.position) {
                            this.show_area(ix, cx);
                        }
                    }),
                )
                .on_drop(cx.listener(move |this, drag: &RowDrag, _, cx| {
                    this.show_area(ix, cx);
                    this.drop_on(drag.row.clone(), None, cx)
                }))
                .on_drop(cx.listener(move |this, drag: &AreaDrag, _, cx| {
                    this.shelf.move_area(&drag.id, &onto);
                    this.save_shelf(cx)
                }))
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    match event.click_count() {
                        2 => this.rename(Naming::Area(id.clone()), window, cx),
                        _ => this.show_area(ix, cx),
                    }
                }))
                .context_menu(move |built, window, cx| menu(built, window, cx));
            areas.push(part.into_any_element());
        }
        let color = cx.theme().foreground.opacity(0.16);
        let left = self.shelf.area as f32 * wide;
        let thumb = glide("area-left", left, SLIDE, move |left| {
            let thumb = div().absolute().top(px(2.)).bottom(px(2.));
            let thumb = thumb.left(px(left + 2.)).w(px(wide - 4.));
            thumb.rounded_full().bg(color)
        });
        h_flex()
            .relative()
            .w_full()
            .h(px(ROW))
            .rounded_full()
            .bg(cx.theme().foreground.opacity(0.06))
            .child(thumb)
            .children(areas)
    }

    pub(super) fn list_item(
        &self,
        side: Side,
        row: Row,
        high: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let reached = side == Side::Left
            && self.navigating
            && self.rail_focus.is_focused(window)
            && self.cursor.as_ref() == Some(&row);
        let held = self.held.as_ref() == Some(&row);
        let accent = cx.theme().primary;
        let plain = |label: &'static str| {
            h_flex()
                .id(label)
                .role(Role::Button)
                .aria_label(label)
                .w(px(RAIL_OPEN))
                .h(px(ROW))
                .pl(px(INDENT))
                .text_sm()
                .cursor_pointer()
                .text_color(cx.theme().muted_foreground)
                .hover(|this| this.bg(cx.theme().sidebar_accent))
                .child(label)
        };
        let item = match &row {
            Row::Section(name) => Some(section(name, cx)),
            Row::Gap => {
                let line = div().w_full().h(px(1.)).bg(cx.theme().sidebar_border);
                let place = h_flex().size_full().px(px(OUTDENT));
                Some(place.child(line).into_any_element())
            }
            Row::Job(id) => self.job(id).map(|job| self.rail_row(side, job, cx)),
            Row::Project(id) => Some(self.project_row(side, id, cx)),
            Row::NewProject => Some(
                plain(to_user::NEW_PROJECT)
                    .on_click(cx.listener(|this, _, window, cx| this.new_project(window, cx)))
                    .into_any_element(),
            ),
            Row::DropArea => Some(
                plain(to_user::REMOVE_AREA)
                    .on_click(
                        cx.listener(|this, _, window, cx| this.activate(Row::DropArea, window, cx)),
                    )
                    .into_any_element(),
            ),
        };
        div()
            .relative()
            .w(px(RAIL_OPEN))
            .h(px(high))
            .flex_shrink_0()
            .when(held, |this| this.opacity(0.45))
            .when(reached, |this| {
                this.child(
                    div()
                        .absolute()
                        .left(px(INSET))
                        .right(px(INSET))
                        .top_0()
                        .h_full()
                        .rounded(cx.theme().radius)
                        .border_1()
                        .border_color(accent.opacity(0.5))
                        .bg(accent.opacity(0.14)),
                )
            })
            .children(item)
            .into_any_element()
    }

    fn row_menu(&self, row: &Row, cx: &mut Context<Self>) -> RowMenu {
        let (masa, row) = (cx.entity(), row.clone());
        Rc::new(move |menu, window, cx| {
            let act =
                |label: &'static str, act: fn(&mut Self, &Row, &mut Window, &mut Context<Self>)| {
                    let (masa, row) = (masa.clone(), row.clone());
                    PopupMenuItem::new(label).on_click(move |_, window, cx| {
                        let (masa, row) = (masa.clone(), row.clone());
                        // Deferred: the closing menu restores the previous focus.
                        window.defer(cx, move |window, cx| {
                            masa.update(cx, |this, cx| act(this, &row, window, cx))
                        });
                    })
                };
            let pin = |pinned: bool| {
                let label = if pinned { to_user::UNPIN } else { to_user::PIN };
                act(label, |this, row, _, cx| this.toggle_pin(row, cx))
            };
            match &row {
                Row::Project(id) => {
                    let shelf = &masa.read(cx).shelf;
                    if shelf.project(id).is_none_or(|p| p.loose) {
                        return menu;
                    }
                    let pinned = shelf.project(id).is_some_and(|p| p.pinned);
                    menu.item(pin(pinned))
                        .item(act(to_user::RENAME, |this, row, window, cx| {
                            if let Row::Project(id) = row {
                                this.rename(Naming::Project(id.clone()), window, cx)
                            }
                        }))
                        .item(act(to_user::REMOVE_PROJECT, |this, row, _, cx| {
                            if let Row::Project(id) = row {
                                this.remove_project(id, cx)
                            }
                        }))
                }
                Row::Job(id) => {
                    let this = masa.read(cx);
                    let pinned = this.shelf.is_pinned(id);
                    let own = this.project_of(id);
                    let spot = own.as_deref().and_then(|own| this.shelf.find(own));
                    let area = spot.map_or(this.shelf.area, |spot| spot.0);
                    let projects = this.shelf.areas[area].projects.iter();
                    let others = projects.filter(|p| own.as_ref() != Some(&p.id));
                    let others: Vec<_> = others.map(|p| (p.id.clone(), p.name.clone())).collect();
                    let menu = menu
                        .item(act(to_user::PUT_IN_TRASH, |this, row, window, cx| {
                            if let Row::Job(id) = row {
                                this.trash(id, window, cx)
                            }
                        }))
                        .item(pin(pinned));
                    if others.is_empty() {
                        return menu;
                    }
                    let (masa, row) = (masa.clone(), row.clone());
                    menu.submenu(to_user::MOVE_TO, window, cx, move |menu, _, _| {
                        others.iter().fold(menu, |menu, (id, name)| {
                            let (masa, row, id) = (masa.clone(), row.clone(), id.clone());
                            menu.item(PopupMenuItem::new(name.clone()).on_click(move |_, _, cx| {
                                let onto = Some(Row::Project(id.clone()));
                                masa.update(cx, |this, cx| this.drop_on(row.clone(), onto, cx))
                            }))
                        })
                    })
                }
                _ => menu,
            }
        })
    }

    fn row_button(
        &self,
        group: &'static str,
        right: f32,
        menu: RowMenu,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let holds = div().id("more").on_click(|_, _, cx| cx.stop_propagation());
        let holds = holds
            .opacity(0.)
            .group_hover(group, |this| this.opacity(1.));
        let holds = holds.absolute().right(px(right)).top_0().h_full().px_1();
        let holds = holds.flex().items_center().rounded(cx.theme().radius);
        holds.bg(cx.theme().sidebar_accent).child(
            Button::new("more")
                .ghost()
                .xsmall()
                .icon(IconName::Ellipsis)
                .dropdown_menu_with_anchor(Anchor::TopRight, move |built, window, cx| {
                    menu(built, window, cx)
                }),
        )
    }

    fn project_row(&self, side: Side, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let Some(project) = self.shelf.project(id) else {
            return div().into_any_element();
        };
        let jobs = self.jobs_in(id);
        let folds = self.folds(side);
        let (open, left) = (folds.is_open(id), side == Side::Left);
        let waiting = !open && jobs.iter().any(|j| j.waiting().is_some());
        let running = !open && jobs.iter().any(|j| j.is_running() || j.busy);
        let (accent, muted) = (cx.theme().primary, cx.theme().muted_foreground);
        let arrow = SharedString::from(format!("arrow-{id}"));
        let folded = glide(arrow, f32::from(open), unfold::FOLD, move |turn| {
            let icon = Icon::new(IconName::ChevronRight).xsmall().text_color(muted);
            icon.rotate(radians(turn * std::f32::consts::FRAC_PI_2))
        });
        let icon = match open {
            _ if project.loose => Lucide::MessagesSquare,
            true => Lucide::FolderOpen,
            false => Lucide::Folder,
        };
        let row = h_flex()
            .relative()
            .id(SharedString::from(format!("project-{id}")))
            .group("project")
            .w(px(RAIL_OPEN - 2. * INSET))
            .h_full()
            .ml(px(INSET))
            .rounded(cx.theme().radius)
            .pl(px(OUTDENT - INSET))
            .gap_2()
            .text_sm();
        if left && self.naming == Some(Naming::Project(id.into())) {
            let name = div().flex_1().pr_3().child(Input::new(&self.name).small());
            return row.child(name).into_any_element();
        }
        let drag = RowDrag {
            row: Row::Project(id.into()),
            name: project.name.clone().into(),
        };
        let (target, clicked) = (id.to_string(), id.to_string());
        let (here, new_in) = (id.to_string(), id.to_string());
        let menu = self.row_menu(&Row::Project(id.into()), cx);
        let (pinned, loose) = (project.pinned, project.loose);
        let area = self.shelf.find(id).filter(|_| !left);
        let area = area.map(|spot| self.shelf.areas[spot.0].name.clone());
        row.debug_selector({
            let name = format!("group-{side:?}-{}", project.name);
            move || name.clone()
        })
        .role(Role::Button)
        .aria_label(project.name.clone())
        .cursor_pointer()
        .hover(|this| this.bg(cx.theme().sidebar_accent))
        .child(Icon::new(icon).small().text_color(muted))
        .child(whole_name("name", project.name.clone(), project.name.clone(), 0.).flex_1())
        .when(waiting && left, |this| {
            let unread = div().flex_shrink_0().text_xs().child(to_user::UNREAD_HERE);
            let unread = unread.when(!loose, |this| {
                this.group_hover("project", |this| this.opacity(0.))
            });
            this.child(unread.text_color(cx.theme().warning))
        })
        .when(waiting && !left, |this| {
            let mark = div().id("unread").flex_shrink_0();
            let mark = mark.child(dot(cx.theme().warning));
            this.child(
                mark.tooltip(|window, cx| Tooltip::new(to_user::UNREAD_HERE).build(window, cx)),
            )
        })
        .when(running && !waiting, |this| {
            this.child(breathing_dot("project-running", accent))
        })
        .when(pinned && left, |this| this.child(pin_mark(muted).pr_1()))
        .children(area.map(|area| {
            let area = div().flex_shrink_0().max_w(px(90.)).truncate().child(area);
            area.text_xs().text_color(muted)
        }))
        .child(div().pr_1().child(folded))
        .when(left && !loose, |this| {
            this.child(self.row_button("project", NEW_HERE + 26., menu.clone(), cx))
        })
        .child(
            h_flex()
                .id("new-here")
                .debug_selector(move || match left {
                    true => format!("new-in-{new_in}"),
                    false => format!("new-in-{new_in}-right"),
                })
                .flex_shrink_0()
                .w(px(NEW_HERE))
                .h_full()
                .justify_center()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    Button::new("new")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Plus)
                        .tooltip(to_user::NEW_JOB_HERE)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.new_job_in(&here, window, cx)
                        })),
                ),
        )
        .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
        .drag_over::<RowDrag>(move |this, _, _, _| this.bg(accent.opacity(0.35)))
        .on_drop(cx.listener(move |this, drag: &RowDrag, _, cx| {
            this.drop_on(drag.row.clone(), Some(Row::Project(target.clone())), cx)
        }))
        .on_click(cx.listener(move |this, _, _, cx| this.toggle_group(side, &clicked, cx)))
        .map(|this| match left && !loose {
            true => this
                .context_menu(move |built, window, cx| menu(built, window, cx))
                .into_any_element(),
            false => this.into_any_element(),
        })
    }

    fn scroll_while_dragging(&mut self, event: &DragMoveEvent<RowDrag>, cx: &mut Context<Self>) {
        let (at, bounds) = (event.event.position, event.bounds);
        if !bounds.contains(&at) {
            return;
        }
        let by = match () {
            _ if at.y < bounds.top() + px(ROW) => px(14.),
            _ if at.y > bounds.bottom() - px(ROW) => px(-14.),
            _ => return,
        };
        let handle = self.rail_folds.scroll.clone();
        let mut offset = handle.offset();
        offset.y = (offset.y + by).clamp(-handle.max_offset().y, px(0.));
        handle.set_offset(offset);
        cx.notify();
    }

    fn rail_row(&self, side: Side, job: &Job, cx: &mut Context<Self>) -> AnyElement {
        let id = job.id.clone();
        let restore_id = id.clone();
        let days_left = job.days_left();
        let left = side == Side::Left;
        let drag = RowDrag {
            row: Row::Job(id.clone()),
            name: job.title.clone().into(),
        };
        let target = (left && !self.show_trash).then(|| job.id.clone());
        let pinned = left && self.shelf.is_pinned(&job.id);
        let menu = self.row_menu(&Row::Job(job.id.clone()), cx);
        let accent = cx.theme().primary;
        let selected = !self.page_is_open() && self.selected.as_ref() == Some(&job.id);
        let parked = job.is_parked();
        let waiting = job.waiting();
        let mark = waiting.map(|w| match w {
            Waiting::Asking => cx.theme().warning,
            Waiting::Failed => cx.theme().danger,
            Waiting::Finished => cx.theme().primary,
        });
        let running = job
            .turns
            .last()
            .and_then(|t| t.answers.iter().find(|a| a.status == AnswerStatus::Running));
        let busy = running.map(busy_with);
        let running = running.map(|a| a.provider);
        let state = match waiting {
            _ if days_left.is_some() => None,
            Some(Waiting::Asking) => Some(to_user::ASKING),
            Some(Waiting::Failed) => Some(to_user::FAILED),
            Some(Waiting::Finished) => Some(to_user::FINISHED),
            None if busy.is_some() => busy,
            None if job.busy => Some(to_user::WORKING),
            None if parked => Some(to_user::PARKED),
            None => None,
        };
        let muted = cx.theme().muted_foreground;
        let row = h_flex()
            .id(SharedString::from(format!("job-{}", job.id)))
            .debug_selector({
                let name = format!("row-{side:?}-{}", job.title);
                move || name.clone()
            })
            .group("job")
            .role(Role::Button)
            .aria_label(job.title.clone())
            .relative()
            .w(px(RAIL_OPEN - 2. * INSET))
            .h_full()
            .ml(px(INSET))
            .rounded(cx.theme().radius)
            .flex_shrink_0()
            .text_sm()
            .cursor_pointer()
            .pl(px(match pinned || days_left.is_some() {
                true => OUTDENT - INSET,
                false => INDENT - INSET,
            }))
            .when(selected, |this| this.bg(cx.theme().sidebar_accent))
            .hover(|this| this.bg(cx.theme().sidebar_accent))
            .child(
                whole_name("name", job.title.clone(), job.whole_title(), 0.)
                    .flex_1()
                    .pr_3()
                    .when(!selected && mark.is_none(), |this| this.text_color(muted)),
            )
            .when_some(state, |this, state| {
                this.child(div().pr_2().text_xs().text_color(muted).child(state))
            })
            .when_some(
                mark.filter(|_| waiting != Some(Waiting::Finished)),
                |this, color| this.child(div().pr_4().child(dot(color))),
            )
            .when_some(running.filter(|_| mark.is_none()), |this, provider| {
                let dot = breathing_dot("running", provider_color(provider));
                this.child(div().pr_4().child(dot))
            })
            .when(job.busy && mark.is_none(), |this| {
                let dot = breathing_dot("running", cx.theme().foreground);
                this.child(div().pr_4().child(dot))
            })
            .when_some(days_left, |this, days| {
                this.child(div().text_xs().text_color(muted).child(to_user::days(days)))
                    .child(
                        div().px_2().child(
                            Button::new("restore")
                                .outline()
                                .xsmall()
                                .label(to_user::RESTORE)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.restore(&restore_id, cx)
                                })),
                        ),
                    )
            })
            .when(left && days_left.is_none(), |this| {
                this.child(self.row_button("job", 0., menu.clone(), cx))
            })
            .when(!left, |this| {
                let ago = to_user::ago(now_millis().saturating_sub(job.updated_at));
                this.child(
                    h_flex()
                        .absolute()
                        .right_0()
                        .top_0()
                        .h_full()
                        .px_2()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().sidebar_accent)
                        .invisible()
                        .text_xs()
                        .text_color(muted)
                        .group_hover("job", |this| this.visible())
                        .child(ago),
                )
            })
            .when(left && days_left.is_none(), |this| {
                this.on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
            })
            .when_some(target, |this, target| {
                this.drag_over::<RowDrag>(move |this, _, _, _| this.bg(accent.opacity(0.2)))
                    .on_drop(cx.listener(move |this, drag: &RowDrag, _, cx| {
                        this.drop_on(drag.row.clone(), Some(Row::Job(target.clone())), cx)
                    }))
            })
            .on_click(
                cx.listener(move |this, _, window, cx| this.select(Some(id.clone()), window, cx)),
            );
        let masa = cx.entity();
        let menu_id = job.id.clone();
        let trashed = days_left.is_some();
        let row = row.context_menu(move |built, window, cx| {
            if !trashed {
                return menu(built, window, cx);
            }
            let (masa, id) = (masa.clone(), menu_id.clone());
            let back = PopupMenuItem::new(to_user::RESTORE);
            built.item(
                back.on_click(move |_, _, cx| masa.update(cx, |this, cx| this.restore(&id, cx))),
            )
        });
        row.into_any_element()
    }

    fn top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.selected_job().map_or(0, |j| j.turns.len());
        let muted = cx.theme().muted_foreground;
        let turns = self.viewed_turn().filter(|_| count > 1).map(|now| {
            let step =
                |id: &'static str, icon, tip: &'static str, by, off, cx: &mut Context<Self>| {
                    Button::new(id)
                        .ghost()
                        .small()
                        .icon(Icon::new(icon))
                        .tooltip(tip)
                        .disabled(off)
                        .on_click(cx.listener(move |this, _, _, cx| this.step_turn(by, cx)))
                };
            let (first, last) = (now == 0, now + 1 == count);
            h_flex()
                .gap_1()
                .text_sm()
                .text_color(muted)
                .child(step(
                    "earlier",
                    IconName::ChevronLeft,
                    to_user::PREVIOUS_QUESTION,
                    -1,
                    first,
                    cx,
                ))
                .child(to_user::question_of(now + 1, count))
                .child(step(
                    "later",
                    IconName::ChevronRight,
                    to_user::NEXT_QUESTION,
                    1,
                    last,
                    cx,
                ))
                .when(!self.is_split() && self.wide > 720., |this| {
                    this.child(div().text_xs().opacity(0.6).child("⌘←  ⌘→"))
                })
        });
        let split = self.is_split();
        h_flex()
            .w_full()
            .h(px(52.))
            .flex_shrink_0()
            .px_6()
            .gap_4()
            .children(self.half_tabs(cx))
            .children(self.back_to_head(cx))
            .child(h_flex().flex_1().min_w_0().children(turns))
            .when(self.selected.is_some() && !split, |this| {
                this.child(
                    Button::new("recents-open")
                        .ghost()
                        .small()
                        .w(px(super::aside::RECENTS))
                        .icon(IconName::PanelRightOpen)
                        .label(to_user::GROUP_RECENT)
                        .on_click(cx.listener(|this, _, _, cx| this.open_recents(cx))),
                )
            })
            .child(match split {
                true => self.close_half_button(cx).into_any_element(),
                false => self.split_button(cx).into_any_element(),
            })
    }

    pub(super) fn helper(&self, id: &'static str, size: f32) -> impl IntoElement {
        let image = self.moods.get(&self.mood()).or(self.still.as_ref());
        let image = image.cloned();
        div()
            .size(px(size))
            .flex_shrink_0()
            .when_some(image, |this, image| {
                this.child(img(image).id(id).size(px(size)))
            })
    }

    fn desk(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let viewed = |this: &mut Self| this.selected.clone().zip(this.viewed_turn());
        let viewed = [viewed(self), self.in_other(viewed).flatten()];
        for (((job, turn, _), _), show) in &self.shows {
            let here = viewed.iter().flatten().any(|(j, t)| (j, t) == (job, turn));
            if !here && show.read(cx).playing {
                show.update(cx, |show, _| show.put_off());
            }
        }
        let swarm = self.selected_job().filter(|job| job.swarm.is_some());
        if let Some(desk) = swarm.and_then(|job| self.swarm_desk(job, cx)) {
            return desk;
        }
        let viewed = self
            .viewed_turn()
            .and_then(|ix| Some((ix, self.selected_job()?.clone())));
        let Some((turn_ix, job)) = viewed else {
            return self.empty_desk(cx);
        };
        let turn = &job.turns[turn_ix];
        let count = turn.answers.len();
        let (left_out, drawn): (Vec<_>, Vec<_>) =
            (0..count).partition(|ix| turn.answers[*ix].has_not_begun());
        let open = self.open_card.filter(|ix| drawn.contains(ix));
        let can_ask = turn_ix + 1 == job.turns.len() && !job.is_running();
        let answered = turn.answers.iter().filter(|a| a.is_shareable()).count();
        let by = self.focused_answer().map(|(_, answer)| answer.provider);
        let by = by.filter(|_| can_ask && answered > 1);
        let merge = by.map(|by| {
            let all = Button::new("merge-all")
                .outline()
                .small()
                .label(to_user::let_merge(by))
                .tooltip(to_user::MERGE_TIP)
                .on_click(cx.listener(|this, _, _, cx| this.merge_focused(cx)));
            h_flex().flex_shrink_0().justify_center().child(all)
        });
        let unchecked = self.unchecked(&job, turn_ix, &left_out, can_ask, cx);
        let single = drawn.len() == 1;
        let cards: Vec<_> = drawn
            .into_iter()
            .map(|ix| {
                let state = CardState {
                    single,
                    open: single || open == Some(ix),
                    narrow: open.is_some_and(|o| o != ix),
                    can_ask,
                };
                self.card((job.id.clone(), turn_ix, ix), turn, state, window, cx)
            })
            .collect();
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .px_6()
            .gap_4()
            .child(self.prompt(turn, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_initial()
                            .min_h_0()
                            .w_full()
                            .gap_3()
                            .items_stretch()
                            .justify_center()
                            .children(cards),
                    )
                    .children(unchecked)
                    .children(merge),
            )
            .into_any_element()
    }

    fn unchecked(
        &self,
        job: &Job,
        turn_ix: usize,
        left_out: &[usize],
        can_ask: bool,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let answers = &job.turns[turn_ix].answers;
        let writer = answers.iter().find(|a| !a.reads)?;
        let checkers: Vec<_> = left_out.iter().map(|ix| answers[*ix].provider).collect();
        if checkers.is_empty() {
            return None;
        }
        let done = writer.status == AnswerStatus::Done;
        let asked = !writer.asked().is_empty();
        let why = to_user::not_checked(writer.provider, done, asked, &checkers);
        let keys: Vec<_> = left_out
            .iter()
            .map(|ix| (job.id.clone(), turn_ix, *ix))
            .collect();
        Some(
            h_flex()
                .flex_shrink_0()
                .flex_wrap()
                .justify_center()
                .gap_2()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(why)
                .when(done && can_ask, |this| {
                    let check = Button::new("check-anyway").outline().small();
                    this.child(check.label(to_user::CHECK_ANYWAY).on_click(cx.listener(
                        move |this, _, _, cx| {
                            for key in &keys {
                                this.retry(key.clone(), cx);
                            }
                        },
                    )))
                }),
        )
    }

    fn notes_used(&self, turn: &Turn, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if turn.notes.is_empty() {
            return None;
        }
        let muted = cx.theme().muted_foreground;
        let shown = self.shown_note.as_ref();
        let names = turn.notes.iter().enumerate().map(|(ix, note)| {
            let path = std::path::Path::new(&note.source);
            let name = path.file_stem().unwrap_or(path.as_os_str());
            let open = shown.is_some_and(|(shown, _)| shown == note);
            let note = note.clone();
            let button = Button::new(("note-used", ix))
                .ghost()
                .xsmall()
                .label(name.to_string_lossy().into_owned())
                .icon(match open {
                    true => IconName::ChevronDown,
                    false => IconName::ChevronRight,
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.shown_note = (!open).then(|| {
                        let text = cx.new(|cx| TextViewState::markdown(&note.text, cx));
                        (note.clone(), text)
                    });
                    cx.notify();
                }));
            div()
                .debug_selector(move || format!("note-used-{ix}"))
                .child(button)
        });
        let names: Vec<_> = names.collect();
        let note = shown.filter(|(note, _)| turn.notes.contains(note));
        let file =
            note.and_then(|(note, _)| Some(self.settings.vault.as_ref()?.join(&note.source)));
        let file = file.filter(|file| file.is_file()).map(|file| {
            let open = Button::new("open-note").ghost().xsmall();
            open.label(to_user::OPEN_FILE)
                .on_click(cx.listener(move |this, _, _, _| {
                    this.backend.runtime.spawn(link::open(file.clone()));
                }))
        });
        let text = note.map(|(_, text)| {
            v_flex()
                .p_3()
                .gap_2()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .text_sm()
                .child(
                    div()
                        .id("note-text")
                        .debug_selector(|| "note-text".into())
                        .max_h(px(260.))
                        .overflow_y_scroll()
                        .child(TextView::new(text).selectable(true)),
                )
                .child(h_flex().children(file))
        });
        Some(
            v_flex()
                .gap_1()
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .text_xs()
                        .text_color(muted)
                        .child(to_user::FROM_YOUR_NOTES)
                        .children(names),
                )
                .children(text),
        )
    }

    fn prompt(&self, turn: &Turn, cx: &mut Context<Self>) -> impl IntoElement {
        let heading = turn.heading();
        let (whole, files) = attach::split(&turn.prompt);
        let hidden = heading != whole;
        let shown = if self.whole_prompt { whole } else { heading };
        let long = shown.chars().count() > 90 || shown.lines().count() > 2;
        v_flex()
            .w_full()
            .flex_shrink_0()
            .gap_1()
            .child(
                div()
                    .id("question")
                    .font_weight(FontWeight::SEMIBOLD)
                    .map(|this| {
                        if long {
                            this.text_base()
                        } else {
                            this.text_xl()
                        }
                    })
                    .map(|this| match self.whole_prompt {
                        true => this.max_h(px(260.)).overflow_y_scroll(),
                        false => this.line_clamp(2).text_ellipsis(),
                    })
                    .child(words("question-words".into(), shown.to_string())),
            )
            .when(long || hidden || self.whole_prompt, |this| {
                let label = match self.whole_prompt {
                    true => to_user::SHOW_LESS,
                    false => to_user::SHOW_WHOLE,
                };
                let more = Button::new("whole-question").ghost().xsmall().label(label);
                this.child(h_flex().child(more.on_click(cx.listener(|this, _, _, cx| {
                    this.whole_prompt = !this.whole_prompt;
                    cx.notify();
                }))))
            })
            .children(attachments("question", &files, cx))
            .children(self.notes_used(turn, cx))
    }

    fn steps_view(
        &self,
        key: &AnswerKey,
        steps: &[Step],
        start: usize,
        live: bool,
        color: Hsla,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const FEW: usize = 3;
        let id = format!("{}-{}-{}-{start}", key.0, key.1, key.2);
        let muted = cx.theme().muted_foreground;
        let group = (key.clone(), start, true);
        let open = self.open_steps.contains(&group);
        let out = self.steps_out(&group);
        let thinks = |step: &Step| step.tool == Some(Tool::Think);
        let tools: Vec<_> = steps.iter().filter_map(|s| s.tool).collect();
        let calls = tools.iter().filter(|tool| **tool != Tool::Think).count();
        let head = (calls > FEW).then(|| {
            let arrow = turning_arrow(format!("steps-arrow-{id}"), open, |arrow| arrow.small());
            h_flex()
                .id(SharedString::from(format!("steps-{id}")))
                .debug_selector(|| "steps".into())
                .role(Role::Button)
                .gap_2()
                .py_1()
                .cursor_pointer()
                .hover(|this| this.text_color(cx.theme().foreground))
                .child(arrow)
                .child(to_user::steps(&tools))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_steps(group.clone(), cx)
                }))
        });
        let shown = match () {
            _ if head.is_none() => 0,
            _ if live => steps.len() - 1,
            _ => steps.len(),
        };
        let rows = steps.iter().enumerate();
        let errand = |step: &Step| {
            to_user::names_of_sub_agents(&step.what).is_some() || team::suggestion(step).is_some()
        };
        let thought = steps.iter().rposition(thinks).filter(|_| live);
        let stays = |ix: usize, step: &Step| {
            ix >= shown || step.running || errand(step) || thought == Some(ix)
        };
        let rows = rows.filter(|(ix, step)| out > 0. || stays(*ix, step));
        let row = |ix: usize, step: &Step, cx: &mut Context<Self>| {
            if let Some(team) = self.sub_agents_view(key, step, cx) {
                return team;
            }
            if let Some(card) = self.suggestion_view(key, step, cx) {
                return card;
            }
            let one = (key.clone(), start + ix, false);
            let open = self.open_steps.contains(&one);
            let out = self.steps_out(&one);
            let tool = step.tool.unwrap_or(Tool::Other);
            if tool == Tool::Think {
                let name = format!("{id}-{ix}");
                let latest = thought == Some(ix);
                return self.thought_view(&name, step, one, latest, color, cx);
            }
            let icon = match tool {
                Tool::Read => Icon::new(IconName::BookOpen),
                Tool::Write => Icon::new(IconName::FileText),
                Tool::Run => Icon::new(IconName::SquareTerminal),
                Tool::Web | Tool::Page => Icon::new(IconName::Globe),
                Tool::Find => Icon::new(IconName::Search),
                Tool::Open => Icon::new(IconName::FolderOpen),
                Tool::Board => Icon::new(gpui_kit::assets::IconName::MessageSquare),
                Tool::Use | Tool::Think | Tool::Other => Icon::new(IconName::Settings2),
            };
            let mark = match (step.running, step.failed) {
                (true, _) => {
                    let dot = breathing_dot(SharedString::from(format!("live-{id}-{ix}")), color);
                    div().px_1().child(dot).into_any_element()
                }
                (_, true) => Icon::new(IconName::CircleX)
                    .small()
                    .text_color(cx.theme().danger)
                    .into_any_element(),
                _ => icon.small().into_any_element(),
            };
            let line = h_flex()
                .id(SharedString::from(format!("step-{id}-{ix}")))
                .debug_selector(move || format!("step-{ix}"))
                .role(Role::Button)
                .w_full()
                .gap_2()
                .py_0p5()
                .cursor_pointer()
                .when(step.running, |this| this.text_color(cx.theme().foreground))
                .hover(|this| this.text_color(cx.theme().foreground))
                .child(mark)
                .child(div().min_w_0().truncate().child(to_user::step(
                    tool,
                    &step.what,
                    step.running,
                )))
                .children(step.lines().map(|lines| lines_view(lines, cx)))
                .child(turning_arrow(
                    format!("step-arrow-{id}-{ix}"),
                    open,
                    |arrow| arrow.xsmall(),
                ))
                .when(step.behind, |this| {
                    let color = cx.theme().warning;
                    this.child(
                        div()
                            .flex_shrink_0()
                            .px_2()
                            .rounded_full()
                            .text_xs()
                            .bg(color.opacity(0.15))
                            .text_color(color)
                            .child(match step.running {
                                true => to_user::RUNS_BEHIND,
                                false => to_user::RAN_BEHIND,
                            }),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_steps(one.clone(), cx)
                }));
            let whole = (out > 0.).then(|| {
                let written = tool == Tool::Write && !step.failed;
                let output = match (step.output.is_empty(), step.running) {
                    _ if written && to_user::only_says_written(&step.output) => String::new(),
                    (false, _) => to_user::step_output(&step.output),
                    (true, false) => to_user::NO_STEP_OUTPUT.into(),
                    (true, true) => String::new(),
                };
                let (chain, rest) = trace::steps(&step.detail, &step.output);
                let detail = format!("detail-{id}-{ix}");
                let call = fields::call_view(&detail, &step.detail, cx);
                let is_call = call.is_some();
                let nothing = is_call && matches!(output.trim(), "[]" | "{}" | "null" | "\"\"");
                let detail = match step.is_command() {
                    _ if is_call => div().children(call).into_any_element(),
                    true => command_view(detail, &step.detail, cx).into_any_element(),
                    false if tool == Tool::Write => {
                        written_view(&detail, &step.detail, step.running, cx).into_any_element()
                    }
                    false => words(detail, step.detail.clone()).into_any_element(),
                };
                let whole = v_flex()
                    .gap_2()
                    .child(div().text_color(cx.theme().foreground).child(detail))
                    .when(nothing, |this| {
                        let empty = div().text_sm().text_color(cx.theme().foreground);
                        let empty = empty.font_family(cx.theme().font_family.clone());
                        this.child(empty.child(to_user::CAME_EMPTY))
                    })
                    .when(is_call && !nothing && !output.is_empty(), |this| {
                        this.child(fields::title(to_user::CAME, cx).pt_2())
                    })
                    .when(!nothing && !output.is_empty(), |this| {
                        let output = output_view(format!("output-{id}-{ix}"), &output, cx);
                        let output =
                            output.when(is_call, |this| this.text_color(cx.theme().foreground));
                        this.child(
                            output.when(step.failed, |this| this.text_color(cx.theme().danger)),
                        )
                    });
                let whole = match chain.is_empty() {
                    true => whole,
                    false => chain_view(&format!("{id}-{ix}"), chain, rest, cx),
                };
                let ground = cx.theme().background;
                let radius = cx.theme().radius;
                let whole = whole
                    .p_3()
                    .max_h(px(320.))
                    .rounded(radius)
                    .bg(ground)
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_xs();
                let whole = scroll_box(SharedString::from(format!("whole-{id}-{ix}")), whole);
                let held = key.clone();
                let whole = div()
                    .pl_6()
                    .py_1()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, _| {
                            if let Some(place) = this.places.get_mut(&held) {
                                place.loose = true;
                            }
                        }),
                    )
                    .child(whole.on(ground, radius));
                let scroll = self.places.get(key).filter(|_| open);
                let scroll = scroll.map(|place| place.scroll.clone());
                unfold(format!("unfold-{id}-{ix}"), out, whole).reveal(scroll)
            });
            let written = match tool == Tool::Write && step.running {
                true => &step.detail,
                false => &step.output,
            };
            let last = written.lines().rev().find(|line| !line.trim().is_empty());
            let last = last.filter(|_| step.running && !open).map(|last| {
                div()
                    .ml_6()
                    .truncate()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_xs()
                    .text_color(muted)
                    .child(last.trim().to_string())
            });
            let row = v_flex().w_full().child(line);
            row.children(last).children(whole).into_any_element()
        };
        let reveal = |open: bool| {
            let place = self.places.get(key).filter(|_| open);
            place.map(|place| place.scroll.clone())
        };
        // Rows that come and go together are opened as one.
        let mut shown_rows: Vec<AnyElement> = Vec::new();
        let mut folded: Vec<AnyElement> = Vec::new();
        for (ix, step) in rows {
            let stay = stays(ix, step);
            if stay && !folded.is_empty() {
                let rows = v_flex().w_full().children(std::mem::take(&mut folded));
                let rows = unfold(format!("unfold-rows-{id}-{ix}"), out, rows);
                shown_rows.push(rows.reveal(reveal(open)).into_any_element());
            }
            let row = row(ix, step, cx);
            match stay {
                true => shown_rows.push(row),
                false => folded.push(row),
            }
        }
        if !folded.is_empty() {
            let rows = unfold(
                format!("unfold-rows-{id}"),
                out,
                v_flex().w_full().children(folded),
            );
            shown_rows.push(rows.reveal(reveal(open)).into_any_element());
        }
        v_flex()
            .w_full()
            .flex_shrink_0()
            .text_sm()
            .text_color(muted)
            .children(head)
            .children(shown_rows)
            .into_any_element()
    }

    fn thought_view(
        &self,
        name: &str,
        step: &Step,
        key: (AnswerKey, usize, bool),
        latest: bool,
        color: Hsla,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const SHORT: usize = 320;
        let long = step.detail.chars().count() > SHORT;
        let opens = !step.running && (long || !latest);
        let open = self.open_steps.contains(&key);
        let out = self.steps_out(&key);
        let text = step.detail.trim().replace("**", "");
        let text = match long && !open && !step.running {
            true => text.chars().take(SHORT).collect::<String>() + "…",
            false => text,
        };
        let mark = match step.running {
            true => {
                let dot = breathing_dot(SharedString::from(format!("thinks-{name}")), color);
                div().px_1().child(dot).into_any_element()
            }
            false => Icon::new(gpui_kit::assets::IconName::Brain)
                .small()
                .into_any_element(),
        };
        let head = h_flex()
            .id(SharedString::from(format!("thought-{name}")))
            .gap_2()
            .py_0p5()
            .child(mark)
            .child(to_user::step(Tool::Think, "", step.running))
            .when(opens, |this| {
                let arrow = format!("thought-arrow-{name}");
                let arrow = turning_arrow(arrow, open, |arrow| arrow.xsmall());
                this.role(Role::Button)
                    .cursor_pointer()
                    .hover(|this| this.text_color(cx.theme().foreground))
                    .child(arrow)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_steps(key.clone(), cx)
                    }))
            });
        v_flex()
            .debug_selector(|| "thought".into())
            .w_full()
            .pb_1()
            .child(head)
            .when(step.running || latest || out > 0., |this| {
                let words = words(format!("thought-words-{name}"), text);
                let out = if step.running || latest { 1. } else { out };
                let id = format!("unfold-thought-{name}");
                this.child(unfold(id, out, div().pl_6().child(words)))
            })
            .into_any_element()
    }

    fn step_button(
        &self,
        key: &DrawingKey,
        by: isize,
        height: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (now, count) = self.frame(key, cx).unwrap_or_default();
        let usable = now.checked_add_signed(by).is_some_and(|ix| ix < count);
        let (name, icon, label) = match by {
            ..0 => ("back", IconName::ChevronLeft, to_user::PREVIOUS_PICTURE),
            _ => ("on", IconName::ChevronRight, to_user::NEXT_PICTURE),
        };
        let id = format!("{name}-{}", picture_id(key));
        let key = key.clone();
        control(id, icon, label, height, cx)
            .when(!usable, |this| this.opacity(0.35))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.step_picture(key.clone(), by, cx)
            }))
    }

    fn figure(
        &self,
        key: DrawingKey,
        whole: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let show = self.shows.get(&key)?.clone();
        let state = show.read(cx);
        let muted = cx.theme().muted_foreground;
        let Some(spec) = &state.spec else {
            let text = div().text_sm().text_color(muted);
            return Some(text.child(to_user::BROKEN_FIGURE).into_any_element());
        };
        let (now, count) = (state.at, spec.steps());
        let (playing, over) = (state.playing, state.is_over());
        let title = spec.title().to_string();
        let caption = spec.caption(now).to_string();
        let longest = (0..count).map(|ix| spec.caption(ix).chars().count());
        let longest = longest.max().unwrap_or(0);
        let id = picture_id(&key);
        let height = if whole { 56. } else { 36. };
        let accent = cx.theme().primary;
        let faint = cx.theme().foreground.opacity(0.18);
        let open_key = key.clone();
        let paper = div()
            .id(SharedString::from(format!("figure-{id}")))
            .role(Role::Button)
            .aria_label(title)
            .w_full()
            .rounded(cx.theme().radius * 1.5)
            .overflow_hidden()
            .bg(rgb(0x14161b))
            .map(|this| match whole {
                true => this.flex_1().min_h_0(),
                false => this.flex_shrink_0(),
            })
            .child(show::paper(&show, whole, window, cx))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.stage = (!whole).then(|| open_key.clone());
                cx.notify();
            }));
        let controls = (count > 1).then(|| {
            let (icon, label) = match (playing, over) {
                (true, _) => (IconName::Pause, to_user::PAUSE_FIGURE),
                (_, true) => (IconName::RotateCw, to_user::REPLAY_FIGURE),
                _ => (IconName::Play, to_user::PLAY_FIGURE),
            };
            let play_key = key.clone();
            let play = control(format!("play-{id}"), icon, label, height, cx).on_click(
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.touched = Some(play_key.clone());
                    show.update(cx, |show, cx| show.play_or_pause(cx))
                }),
            );
            let back = self.step_button(&key, -1, height, cx);
            let on = self.step_button(&key, 1, height, cx);
            let steps = (0..count).map(|ix| {
                let key = key.clone();
                h_flex()
                    .id(SharedString::from(format!("step-{id}-{ix}")))
                    .role(Role::Button)
                    .aria_label(format!("{} / {count}", ix + 1))
                    .flex_1()
                    .max_w(px(90.))
                    .h(px(height))
                    .cursor_pointer()
                    .hover(|this| this.opacity(0.7))
                    .child(div().w_full().h(px(5.)).rounded_full().bg(if ix <= now {
                        accent
                    } else {
                        faint
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.show_picture(key.clone(), ix, cx)
                    }))
            });
            h_flex()
                .w_full()
                .flex_shrink_0()
                .gap_2()
                .child(back)
                .child(play)
                .child(on)
                .children(steps)
        });
        let lines = (longest as f32 / 85.).ceil();
        Some(
            v_flex()
                .w_full()
                .max_w(px(if whole { 4000. } else { 900. }))
                .gap_2()
                .when(whole, |this| this.h_full())
                .when(!whole, |this| this.flex_shrink_0())
                .child(paper)
                .when(longest > 0, |this| {
                    this.child(
                        div()
                            .flex_shrink_0()
                            .min_h(px(lines * if whole { 30. } else { 24. }))
                            .font_weight(FontWeight::MEDIUM)
                            .when(whole, |this| this.text_xl())
                            .child(caption),
                    )
                })
                .children(controls)
                .into_any_element(),
        )
    }

    fn picture(&self, key: DrawingKey, whole: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let drawing = self.drawing(&key)?;
        let count = drawing.pictures.len();
        let now = self.pictures.get(&key).copied().unwrap_or(0).min(count - 1);
        let picture = &drawing.pictures[now];
        let accent = cx.theme().primary;
        let id = picture_id(&key);
        let height = if whole { 72. } else { 48. };
        let back = self.step_button(&key, -1, height, cx);
        let on = self.step_button(&key, 1, height, cx);
        let strip = (count > 1).then(|| {
            let small = drawing.pictures.iter().enumerate().map(|(ix, small)| {
                let key = key.clone();
                div()
                    .id(SharedString::from(format!("small-{id}-{ix}")))
                    .role(Role::Button)
                    .aria_label(format!("{} / {count}", ix + 1))
                    .flex_shrink_0()
                    .h(px(height))
                    .w(px(height * small.ratio))
                    .rounded(cx.theme().radius)
                    .overflow_hidden()
                    .border_2()
                    .border_color(if ix == now {
                        accent
                    } else {
                        transparent_black()
                    })
                    .when(ix != now, |this| this.opacity(0.55))
                    .hover(|this| this.opacity(1.))
                    .cursor_pointer()
                    .child(
                        img(small.file.clone())
                            .size_full()
                            .object_fit(ObjectFit::Contain),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.show_picture(key.clone(), ix, cx)
                    }))
            });
            h_flex()
                .id(SharedString::from(format!("strip-{id}")))
                .flex_shrink_0()
                .max_w_full()
                .overflow_x_scroll()
                .restrict_scroll_to_axis()
                .gap_2()
                .child(back)
                .child(on)
                .children(small)
        });
        let open_key = key.clone();
        let image = div()
            .id(SharedString::from(format!("picture-{id}")))
            .role(Role::Button)
            .aria_label(drawing.title.clone())
            .rounded(cx.theme().radius * 1.5)
            .overflow_hidden()
            .bg(rgb(0x14161b))
            .map(|this| match whole {
                true => this.w_full().flex_1().min_h_0(),
                false => this
                    .flex_shrink_0()
                    .w(px(300. * picture.ratio))
                    .max_w_full()
                    .aspect_ratio(picture.ratio),
            })
            .child(
                img(picture.file.clone())
                    .size_full()
                    .object_fit(ObjectFit::Contain)
                    .with_animation(
                        SharedString::from(format!("picture-{id}-{now}-{whole}")),
                        Animation::new(ENTER).with_easing(ease_out_quint()),
                        |this, delta| this.opacity(0.4 + 0.6 * delta),
                    ),
            )
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.stage = (!whole).then(|| open_key.clone());
                cx.notify();
            }));
        let caption = Some(picture.caption.clone()).filter(|c| !c.is_empty());
        Some(
            v_flex()
                .w_full()
                .gap_2()
                .when(whole, |this| this.h_full())
                .when(!whole, |this| this.flex_shrink_0())
                .child(image)
                .children(strip)
                .children(caption.map(|caption| {
                    div()
                        .flex_shrink_0()
                        .child(caption)
                        .map(|this| match whole {
                            true => this.text_xl(),
                            false => this.text_sm(),
                        })
                }))
                .into_any_element(),
        )
    }

    fn stage_view(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let key = self.stage.clone()?;
        let picture = match self.shows.contains_key(&key) {
            true => self.figure(key, true, window, cx),
            false => self.picture(key, true, cx),
        }?;
        Some(
            div()
                .id("stage")
                .track_focus(&self.stage_focus)
                .key_context("Stage")
                .absolute()
                .inset_0()
                .p_8()
                .occlude()
                .bg(cx.theme().background)
                .child(picture),
        )
    }

    fn follow_down(
        &mut self,
        key: &AnswerKey,
        answer: &Answer,
        single: bool,
    ) -> (ScrollHandle, Option<bool>) {
        let place = self.places.entry(key.clone()).or_default();
        let size = answer.text.len() + answer.steps.len();
        if !single && place.size.is_none() && answer.status != AnswerStatus::Running {
            (place.loose, place.size) = (true, Some(size));
        }
        if let Some((top, since)) = &mut place.back {
            place.scroll.set_offset(point(px(0.), *top));
            let since = *since.get_or_insert_with(Instant::now);
            place.back.take_if(|_| since.elapsed() >= SETTLE);
        }
        let left = place.scroll.max_offset().y + place.scroll.offset().y;
        let at_end = left <= px(AT_END);
        let settled = |at: &mut Instant| at.elapsed() > unfold::FOLD * 2;
        let closed = place.closed.take_if(settled).is_some();
        if std::mem::take(&mut place.moved) || closed {
            place.loose = !at_end;
        }
        if !place.loose {
            if place.size != Some(size) {
                place.changed = Some(Instant::now());
            }
            place.size = Some(size);
            // Text and drawings need a few frames to reach their final height.
            let settling = place.changed.is_some_and(|at| at.elapsed() < SETTLE);
            if settling || answer.status == AnswerStatus::Running {
                place.scroll.scroll_to_bottom();
                return (place.scroll.clone(), None);
            }
        }
        let new = place.size.is_some_and(|seen| size > seen);
        (place.scroll.clone(), (!at_end).then_some(new))
    }

    /// A question alone is answered with one click, more of them are sent together.
    fn choice_row(
        &self,
        key: &AnswerKey,
        provider: Provider,
        (nth, of): (usize, usize),
        choices: Vec<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let alone = of == 1;
        let long = choices.iter().any(|choice| choice.chars().count() > 40);
        if alone && !long {
            let buttons = choices.into_iter().enumerate().map(|(ix, choice)| {
                let (job, text) = (key.0.clone(), choice.clone());
                Button::new(SharedString::from(format!("pick-{}-{ix}", key.2)))
                    .small()
                    .when(ix == 0, |this| this.primary())
                    .label(choice)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.reply_in(&job, Some(provider), text.clone(), cx);
                    }))
            });
            let row = h_flex().flex_shrink_0().py_1().gap_2().flex_wrap();
            return row.children(buttons).into_any_element();
        }
        let muted = cx.theme().muted_foreground;
        let color = provider_color(provider);
        let picks = self.picks.get(key);
        let picked = picks.and_then(|picks| picks.get(&nth)).copied();
        let rows = choices.into_iter().enumerate().map(|(ix, choice)| {
            let on = picked == Some(ix);
            let name = format!("pick-{}-{nth}-{ix}", key.2);
            let (key, text) = (key.clone(), choice.clone());
            h_flex()
                .id(SharedString::from(name.clone()))
                .debug_selector(move || name)
                .role(Role::Button)
                .aria_label(choice.clone())
                .w_full()
                .px_3()
                .py_2()
                .gap_3()
                .rounded(cx.theme().radius * 1.5)
                .border_1()
                .border_color(if on { color } else { cx.theme().border })
                .when(on, |this| this.bg(color.opacity(0.16)))
                .cursor_pointer()
                .hover(|this| this.bg(cx.theme().foreground.opacity(0.06)))
                .when(!alone, |this| {
                    let mark = h_flex()
                        .flex_shrink_0()
                        .size(px(16.))
                        .justify_center()
                        .rounded_full()
                        .border_1();
                    this.child(match on {
                        false => mark.border_color(muted.opacity(0.6)),
                        true => mark.border_color(color).bg(color).child(
                            Icon::new(IconName::Check)
                                .size(px(11.))
                                .text_color(gpui_kit::white()),
                        ),
                    })
                })
                .child(div().flex_1().min_w_0().child(choice))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if alone {
                        this.reply_in(&key.0, Some(provider), text.clone(), cx);
                        return;
                    }
                    this.picks.entry(key.clone()).or_default().insert(nth, ix);
                    cx.notify();
                }))
        });
        let rows: Vec<_> = rows.collect();
        let send = (!alone && nth + 1 == of).then(|| {
            let key = key.clone();
            let ready = picks.is_some_and(|picks| picks.len() == of);
            div().debug_selector(|| "send-picks".into()).child(
                Button::new("send-picks")
                    .small()
                    .primary()
                    .label(to_user::SEND)
                    .disabled(!ready)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.send_picks(&key, cx)
                    })),
            )
        });
        v_flex()
            .flex_shrink_0()
            .w_full()
            .pb_2()
            .gap_2()
            .children(rows)
            .children(send.map(|send| h_flex().pt_2().child(send)))
            .into_any_element()
    }

    fn send_picks(&mut self, key: &AnswerKey, cx: &mut Context<Self>) {
        let turn = self.job(&key.0).and_then(|job| job.turns.get(key.1));
        let Some(answer) = turn.and_then(|turn| turn.answers.get(key.2)) else {
            return;
        };
        let provider = answer.provider;
        let asked = answer.asked();
        let picks = self.picks.get(key).into_iter().flatten();
        let said = picks.filter_map(|(nth, ix)| {
            let asked = asked.get(*nth)?;
            Some(format!("{} {}", asked.question, asked.choices.get(*ix)?))
        });
        let said = said.collect::<Vec<_>>().join("\n");
        if self.reply_in(&key.0, Some(provider), said, cx) {
            self.picks.remove(key);
        }
    }

    fn down_arrow(
        &self,
        key: &AnswerKey,
        new: bool,
        color: Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let key = key.clone();
        let arrow = h_flex()
            .id("down")
            .role(Role::Button)
            .aria_label(to_user::TO_THE_END)
            .h(px(32.))
            .min_w(px(32.))
            .justify_center()
            .gap_1()
            .rounded_full()
            .border_1()
            .shadow_md()
            .text_sm()
            .cursor_pointer()
            .map(|this| match new {
                true => this
                    .px_3()
                    .bg(color)
                    .border_color(color)
                    .text_color(gpui_kit::white())
                    .child(to_user::NEW_BELOW),
                false => this
                    .bg(cx.theme().background)
                    .border_color(cx.theme().border)
                    .hover(|this| this.border_color(color)),
            })
            .child(Icon::new(IconName::ArrowDown).small())
            .tooltip(|window, cx| Tooltip::new(to_user::TO_THE_END_KEY).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if let Some(place) = this.places.get_mut(&key) {
                    place.go_to_end();
                }
                cx.notify();
            }));
        h_flex()
            .absolute()
            .bottom_2()
            .left_0()
            .right_0()
            .justify_center()
            .child(arrow)
    }

    fn card(
        &mut self,
        key: AnswerKey,
        turn: &Turn,
        state: CardState,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let answer = &turn.answers[key.2];
        let provider = answer.provider;
        let color = provider_color(provider);
        let running = answer.status == AnswerStatus::Running;
        let muted = cx.theme().muted_foreground;
        let card_ix = key.2;
        let id = format!("{}-{}-{}", key.0, key.1, key.2);
        let pieces = match state.narrow {
            true => Vec::new(),
            false => self.pieces(&key, cx),
        };
        let last = pieces.len().saturating_sub(1);
        let asks = matches!(pieces.last(), Some(Piece::Choices(_)));
        let step = |piece: &Piece| matches!(piece, Piece::Did(_) | Piece::Said(_));
        let after = pieces.iter().rposition(step).map_or(0, |ix| ix + 1);
        let questions = pieces[after..].iter();
        let questions = questions.filter(|piece| matches!(piece, Piece::Choices(_)));
        let (mut asked, questions) = (0, questions.count());
        let mut pieces: Vec<_> = pieces
            .into_iter()
            .enumerate()
            .filter_map(|(ix, piece)| match piece {
                Piece::Text(text, _) => Some(
                    div()
                        .w_full()
                        .flex_shrink_0()
                        .child(
                            TextView::new(&text)
                                .on_link_click({
                                    let (this, id) = (cx.entity().downgrade(), Some(key.0.clone()));
                                    move |link, _, _, cx| {
                                        this.update(cx, |this, cx| {
                                            this.open_link(link, id.as_deref(), cx)
                                        })
                                        .ok();
                                    }
                                })
                                .selectable(true)
                                .stream_fade(running && ix == last),
                        )
                        .into_any_element(),
                ),
                Piece::Figure(key) => self.figure(key, false, window, cx),
                Piece::Did(steps) => Some(self.steps_view(
                    &key,
                    &answer.steps[steps.clone()],
                    steps.start,
                    running && ix == last,
                    color,
                    cx,
                )),
                Piece::Said(step) => Some(said(
                    &format!("said-{}-{}-{}-{step}", key.0, key.1, key.2),
                    &answer.steps[step].what,
                    None,
                    cx,
                )),
                Piece::Choices(choices) => {
                    let open = asks && ix >= after && state.can_ask && !state.narrow;
                    let place = (asked, questions);
                    asked += usize::from(ix >= after);
                    open.then(|| self.choice_row(&key, provider, place, choices, cx))
                }
                Piece::Unfinished => Some(
                    h_flex()
                        .flex_shrink_0()
                        .gap_2()
                        .text_sm()
                        .text_color(muted)
                        .child(breathing_dot("drawing", color))
                        .child(to_user::DRAWING)
                        .into_any_element(),
                ),
            })
            .collect();
        let others = (!state.narrow).then(|| self.other_sub_agents(&key, cx));
        pieces.extend(others.flatten());
        if !state.narrow {
            pieces.extend(self.swarms_from(&key, cx));
        }
        let held = self.to_check.contains_key(&key);
        let status = match answer.status {
            AnswerStatus::Running if held => {
                let writer = turn.answers.iter().find(|a| !a.reads);
                writer.map(|a| to_user::waits_to_check(a.provider))
            }
            AnswerStatus::Running if answer.checks => Some(to_user::CHECKING.into()),
            AnswerStatus::Running if only_background_left(answer) => {
                Some(to_user::WAITS_FOR_COMMAND.into())
            }
            AnswerStatus::Running => Some(busy_with(answer).into()),
            AnswerStatus::Stopped => Some(match &answer.stopped_by {
                Some(by) => to_user::stopped_by(by),
                None => to_user::STOPPED.into(),
            }),
            AnswerStatus::Failed => Some(to_user::FAILED.into()),
            AnswerStatus::Done => None,
        };
        let dragged = self.dragging.as_ref().map(|d| d.key.clone());
        let is_held = dragged.as_ref() == Some(&key);
        let accepts = dragged.is_some()
            && !is_held
            && state.can_ask
            && answer.is_shareable()
            && self.has_agent(provider);
        let drag = (!running && !answer.text.trim().is_empty()).then(|| CardDrag {
            key: key.clone(),
            provider,
        });
        let workspace = cx.entity().downgrade();
        let pick_up = move |drag: &CardDrag, _: Point<Pixels>, _: &mut Window, cx: &mut App| {
            workspace
                .update(cx, |this, cx| {
                    this.dragging = Some(drag.clone());
                    cx.notify();
                })
                .ok();
            cx.new(|_| drag.clone())
        };
        let header = h_flex()
            .id("header")
            .flex_shrink_0()
            .gap_2()
            .px_4()
            .py_3()
            .text_sm()
            .map(|this| match running && !held {
                true => this.child(breathing_dot("breath", color)),
                false => this.child(dot(color)),
            })
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(provider.name()),
            )
            .when(!state.narrow && !answer.model.is_empty(), |this| {
                this.child(div().flex_shrink_0().text_xs().text_color(muted).child(
                    to_user::with_effort(&self.model_name(provider, &answer.model), &answer.effort),
                ))
            })
            .when(answer.reads && status.is_none() && !state.narrow, |this| {
                this.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(muted)
                        .child(match answer.checks {
                            true => to_user::CHECKED,
                            false => to_user::ONLY_READ,
                        }),
                )
            })
            .when_some(status, |this, status| {
                let color = match answer.status {
                    AnswerStatus::Failed => cx.theme().danger,
                    _ => muted,
                };
                this.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(color)
                        .child(status),
                )
            })
            .when(!state.single && !state.narrow, |this| {
                let (icon, label) = match state.open {
                    true => (IconName::Minimize, to_user::SHRINK),
                    false => (IconName::Maximize, to_user::ENLARGE),
                };
                this.child(div().flex_1()).child(
                    div().flex_shrink_0().child(
                        Button::new("size")
                            .ghost()
                            .xsmall()
                            .icon(icon)
                            .map(|this| match window.viewport_size().width < px(NARROW) {
                                true => this.tooltip(label),
                                false => this.label(label),
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.toggle_card(card_ix, cx)
                            })),
                    ),
                )
            })
            .when(!state.single && !state.narrow, |this| {
                this.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_card(card_ix, cx)))
            })
            .when(!state.narrow, |this| match drag.clone() {
                Some(drag) => this.on_drag(drag, pick_up.clone()),
                None => this,
            });
        let gist = state.narrow.then(|| {
            let (words, color) = match &answer.error {
                Some(error) => (error.clone(), cx.theme().danger),
                None => (answer.words().replace(['*', '`', '#'], ""), muted),
            };
            let words: String = words.chars().take(400).collect();
            div()
                .text_xs()
                .text_color(color)
                .line_clamp(12)
                .text_ellipsis()
                .child(words)
        });
        let (scroll, below) = self.follow_down(&key, answer, state.single);
        let (wheeled, held) = (key.clone(), key.clone());
        let body = v_flex()
            .id("body")
            .flex_initial()
            .min_h_0()
            .overflow_y_scroll()
            .restrict_scroll_to_axis()
            .track_scroll(&scroll)
            .on_scroll(cx.listener(move |this, event, window, cx| {
                page_scrolls(event, window);
                if let Some(place) = this.places.get_mut(&wheeled) {
                    place.moved = true;
                    place.back = None;
                }
                cx.notify();
            }))
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, _| {
                if event.dragging()
                    && let Some(place) = this.places.get_mut(&held)
                {
                    place.loose = true;
                }
            }))
            .px_4()
            .pb_3()
            .gap_2()
            .when(!state.narrow, |this| {
                let drawings = 0..answer.drawings.len();
                this.children(drawings.filter_map(|ix| self.picture((key.clone(), ix), false, cx)))
            })
            .children(pieces)
            .children(gist)
            .when_some(
                answer.error.clone().filter(|_| !state.narrow),
                |this, error| {
                    let error = words(format!("error-{id}"), error);
                    this.child(div().text_sm().text_color(cx.theme().danger).child(error))
                },
            );
        let grow = |open: Option<usize>| match open {
            Some(ix) if ix == card_ix => 6.,
            _ => 1.,
        };
        let (from, to) = (grow(self.previous_card), grow(self.open_card));
        let target_key = key.clone();
        v_flex()
            .id(SharedString::from(format!("card-{id}")))
            .group("card")
            .role(Role::Button)
            .aria_label(to_user::answer_of(provider))
            .relative()
            .flex_basis(px(0.))
            .min_w(px(150.))
            .max_h_full()
            .when(state.single, |this| this.max_w(px(820.)))
            .overflow_hidden()
            .rounded(cx.theme().radius * 2.)
            .border_1()
            .border_color(color.opacity(0.45))
            .bg(color.opacity(0.07))
            .when(is_held, |this| this.opacity(0.4))
            .hover(|this| this.border_color(color).bg(color.opacity(0.1)))
            .child(header)
            .child(
                v_flex()
                    .relative()
                    .flex_grow(1.)
                    .flex_shrink(1.)
                    .min_h_0()
                    .child(body)
                    .children(below.map(|new| self.down_arrow(&key, new, color, cx))),
            )
            .when(!running && !state.narrow, |this| {
                this.child(self.card_actions(key, turn, state, cx))
            })
            .when(state.narrow, |this| {
                this.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_card(card_ix, cx)))
                    .when_some(drag, |this, drag| this.on_drag(drag, pick_up))
            })
            .when(accepts, |this| {
                this.child(
                    h_flex()
                        .id("merge")
                        .absolute()
                        .inset_0()
                        .justify_center()
                        .bg(cx.theme().background.opacity(0.8))
                        .text_color(cx.theme().foreground)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(to_user::MERGE)
                        .drag_over::<CardDrag>(move |this, _, _, _| this.bg(color.opacity(0.85)))
                        .on_drop(cx.listener(move |this, drag: &CardDrag, _, cx| {
                            this.dragging = None;
                            if drag.key != target_key {
                                this.merge(&[drag.provider, provider], provider, cx);
                            }
                        })),
                )
            })
            .with_animation(
                SharedString::from(format!("size-{id}-{:?}", self.open_card)),
                Animation::new(ENTER).with_easing(ease_out_quint()),
                move |mut this, delta| {
                    this.style().flex_grow = Some(from + (to - from) * delta);
                    this
                },
            )
            .into_any_element()
    }

    fn card_actions(
        &self,
        key: AnswerKey,
        turn: &Turn,
        state: CardState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let answer = &turn.answers[key.2];
        let author = answer.provider;
        let has_text = !answer.text.trim().is_empty();
        let done = answer.status == AnswerStatus::Done;
        let text = answer.words();
        let (save_key, retry_key) = (key.clone(), key);
        let vault = self.settings.vault.as_ref().filter(|_| done && has_text);
        let checkers: Vec<_> = Provider::ALL
            .into_iter()
            .filter(|p| *p != author && self.has_agent(*p))
            .filter(|p| {
                let done =
                    |a: &Answer| a.checks && (a.status == AnswerStatus::Done || a.has_not_begun());
                let mut others = turn.answers.iter().filter(|a| a.provider == *p);
                answer.reads || !others.any(done)
            })
            .collect();
        h_flex()
            .flex_shrink_0()
            .px_3()
            .pt_2()
            .pb_3()
            .gap_1()
            .flex_wrap()
            .when(!done && state.can_ask, |this| {
                this.child(
                    Button::new("retry")
                        .outline()
                        .xsmall()
                        .label(to_user::RETRY)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.retry(retry_key.clone(), cx)
                        })),
                )
            })
            .when(has_text, |this| {
                this.child(
                    Button::new("copy")
                        .ghost()
                        .xsmall()
                        .label(to_user::COPY)
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
                        }),
                )
            })
            .when_some(vault, |this, vault| {
                let saved = answer.saved;
                this.child(
                    Button::new("save")
                        .ghost()
                        .xsmall()
                        .label(match saved {
                            true => to_user::SAVED_TO_NOTES.into(),
                            false => to_user::save_to(vault),
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            match saved {
                                true => this.open_notes(Some(note_id(&save_key)), window, cx),
                                false => this.save_to_beyin(save_key.clone(), cx),
                            }
                        })),
                )
            })
            .when(done && has_text && state.can_ask, |this| {
                this.children(checkers.into_iter().map(|checker| {
                    Button::new(checker.name())
                        .ghost()
                        .xsmall()
                        .tooltip(to_user::CHECK_TIP)
                        .label(to_user::let_check(checker))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.ask_to_check(author, checker, cx)
                        }))
                }))
            })
    }

    fn drop_tray(&self, drag: &CardDrag, cx: &mut Context<Self>) -> Option<AnyElement> {
        let job = self.job(&drag.key.0)?;
        let answer = job.turns.get(drag.key.1)?.answers.get(drag.key.2)?;
        let done = answer.status == AnswerStatus::Done;
        let can_ask = done && drag.key.1 + 1 == job.turns.len() && !job.is_running();
        let neutral = cx.theme().foreground;
        let author = drag.provider;
        let mut tiles: Vec<Stateful<Div>> = Provider::ALL
            .into_iter()
            .filter(|p| can_ask && *p != author && self.has_agent(*p))
            .map(|checker| {
                drop_tile(
                    checker.name(),
                    provider_color(checker),
                    to_user::SHOULD_CHECK,
                )
                .on_drop(cx.listener(move |this, drag: &CardDrag, _, cx| {
                    this.dragging = None;
                    this.ask_to_check(drag.provider, checker, cx)
                }))
            })
            .collect();
        if done && !answer.saved && self.settings.vault.is_some() {
            tiles.push(
                drop_tile(to_user::NOTES, neutral, to_user::KEEP).on_drop(cx.listener(
                    |this, drag: &CardDrag, _, cx| {
                        this.dragging = None;
                        this.save_to_beyin(drag.key.clone(), cx)
                    },
                )),
            );
        }
        let text = answer.words();
        tiles.push(
            drop_tile(to_user::CLIPBOARD, neutral, to_user::DROP_COPY).on_drop(cx.listener(
                move |this, _: &CardDrag, _, cx| {
                    this.dragging = None;
                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                    cx.notify();
                },
            )),
        );
        Some(
            h_flex()
                .relative()
                .w_full()
                .flex_shrink_0()
                .px_6()
                .py_5()
                .gap_3()
                .children(tiles)
                .with_animation(
                    "tray",
                    Animation::new(ENTER).with_easing(ease_out_quint()),
                    |this, delta| this.opacity(delta).top(px((1. - delta) * 24.)),
                )
                .into_any_element(),
        )
    }

    fn question_card(
        &self,
        question: &approval::Question,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let color = cx.theme().warning;
        v_flex()
            .relative()
            .w_full()
            .max_w(px(868.))
            .mx_auto()
            .flex_shrink_0()
            .px_6()
            .py_5()
            .child(
                v_flex()
                    .gap_3()
                    .p_4()
                    .rounded(cx.theme().radius * 2.)
                    .border_2()
                    .border_color(color)
                    .bg(color.opacity(0.08))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(to_user::asks_permission(&question.agent)),
                    )
                    .when(!question.reason.is_empty(), |this| {
                        let reason = words("asked-reason".into(), question.reason.clone());
                        this.child(div().text_sm().child(reason))
                    })
                    .child(
                        div()
                            .id("action")
                            .max_h(px(160.))
                            .overflow_y_scroll()
                            .p_3()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().muted)
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_xs()
                            .child(words("asked-action".into(), question.action.clone())),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("allow")
                                    .primary()
                                    .small()
                                    .label(to_user::YES)
                                    .tooltip("⌘Enter")
                                    .on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.answer_question(true, cx)
                                        }),
                                    ),
                            )
                            .child(
                                Button::new("deny")
                                    .ghost()
                                    .small()
                                    .label(to_user::NO)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.answer_question(false, cx)
                                    })),
                            ),
                    ),
            )
            .with_animation(
                "question",
                Animation::new(ENTER).with_easing(ease_out_quint()),
                |this, delta| this.opacity(delta).top(px((1. - delta) * 24.)),
            )
    }

    fn key_sheet(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let groups = to_user::SHORTCUTS.iter().map(|(title, keys)| {
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_3()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(*title))
                .children(keys.iter().map(|(key, label)| {
                    v_flex()
                        .child(div().text_sm().child(*label))
                        .child(div().text_xs().text_color(muted).child(*key))
                }))
        });
        div()
            .id("keys")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(cx.theme().background.opacity(0.7))
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_keys = false;
                cx.notify();
            }))
            .child(
                div()
                    .id("all-keys")
                    .flex()
                    .items_start()
                    .gap_8()
                    .w(px(1000.))
                    .max_w(relative(0.94))
                    .max_h(relative(0.94))
                    .overflow_y_scroll()
                    .p_8()
                    .rounded(cx.theme().radius * 3.)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
                    .shadow_lg()
                    .children(groups),
            )
            .with_animation(
                "keys",
                Animation::new(ENTER).with_easing(ease_out_quint()),
                |this, delta| this.opacity(delta),
            )
    }

    fn folder_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.folder().map(|folder| folder_name(folder));
        let button = Button::new("folder")
            .ghost()
            .small()
            .icon(IconName::Folder)
            .child(
                div()
                    .max_w(px(150.))
                    .truncate()
                    .child(name.unwrap_or_else(|| to_user::NO_FOLDER.into())),
            )
            .child(Icon::new(IconName::ChevronDown).xsmall())
            .on_click(cx.listener(|this, _, _, cx| this.pick_folder(cx)));
        self.opens(Menu::Folders, button, cx)
    }

    fn attach_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let button = Button::new("attach")
            .ghost()
            .small()
            .icon(IconName::Plus)
            .child(to_user::ATTACH)
            .child(Icon::new(IconName::ChevronDown).xsmall())
            .on_click(cx.listener(|this, _, _, cx| this.pick_files(cx)));
        self.opens(Menu::Files, button, cx)
    }

    fn opens(&self, menu: Menu, button: Button, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.menu() == Some(menu);
        div()
            .id(match menu {
                Menu::Folders => "folder-place",
                Menu::Files => "attach-place",
                Menu::Engine | Menu::Limits => "agents-place",
            })
            .relative()
            .on_hover(
                cx.listener(move |this, over: &bool, _, cx| this.point_at_button(menu, *over, cx)),
            )
            .child(button.selected(open))
            .when(open, |this| this.child(self.menu_list(menu, cx)))
    }

    fn menu_list(&self, menu: Menu, cx: &mut Context<Self>) -> impl IntoElement {
        let (muted, border) = (cx.theme().muted_foreground, cx.theme().border);
        let (names, chosen) = match menu {
            Menu::Folders => {
                let names = self.folder_choices().iter().map(|(name, _)| name.clone());
                (names.collect::<Vec<_>>(), self.folder_tab)
            }
            Menu::Files => {
                let folders = self.settings.file_folders.iter();
                let names = folders.map(|folder| folder_name(folder));
                (names.collect(), self.file_tab)
            }
            Menu::Engine | Menu::Limits => (vec![], 0),
        };
        let chosen = chosen.min(names.len().saturating_sub(1));
        let (rows, note) = match menu {
            Menu::Folders => self.folder_rows(chosen, cx),
            Menu::Files => self.file_rows(chosen, cx),
            Menu::Engine | Menu::Limits => (vec![], None),
        };
        let tabs = names.into_iter().enumerate().map(|(ix, name)| {
            div()
                .id(("menu-tab", ix))
                .role(Role::Tab)
                .aria_label(name.clone())
                .flex_shrink_0()
                .px_2()
                .py_1()
                .rounded(cx.theme().radius)
                .cursor_pointer()
                .map(|this| match ix == chosen {
                    true => this.bg(cx.theme().secondary),
                    false => this
                        .text_color(muted)
                        .hover(|this| this.text_color(cx.theme().foreground)),
                })
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    match menu {
                        Menu::Folders => this.show_folders_of(ix, cx),
                        Menu::Files => this.file_tab = ix,
                        Menu::Engine | Menu::Limits => {}
                    }
                    cx.notify();
                }))
        });
        let tabs: Vec<_> = tabs.collect();
        let last = match menu {
            Menu::Folders => vec![
                menu_row("other-folder", to_user::OTHER_FOLDER, cx)
                    .child(Icon::new(IconName::FolderOpen).small())
                    .child(to_user::OTHER_FOLDER)
                    .on_click(cx.listener(|this, _, _, cx| this.pick_folder(cx))),
                menu_row("area-folders", to_user::AREA_FOLDERS, cx)
                    .child(Icon::new(IconName::Settings).small())
                    .child(to_user::AREA_FOLDERS)
                    .on_click(cx.listener(|this, _, window, cx| this.change_folders(window, cx))),
            ],
            Menu::Files => vec![
                menu_row("other-file", to_user::OTHER_FILE, cx)
                    .child(Icon::new(IconName::FileText).small())
                    .child(to_user::OTHER_FILE)
                    .tooltip(|window, cx| Tooltip::new(to_user::ATTACH_KEY).build(window, cx))
                    .on_click(cx.listener(|this, _, _, cx| this.pick_files(cx))),
                menu_row("change-folders", to_user::CHANGE_FOLDERS, cx)
                    .child(Icon::new(IconName::Settings).small())
                    .child(to_user::CHANGE_FOLDERS)
                    .on_click(cx.listener(|this, _, window, cx| this.change_folders(window, cx))),
            ],
            Menu::Engine | Menu::Limits => vec![],
        };
        let (list_id, motion) = match menu {
            Menu::Folders => ("folder-rows", "folder-menu"),
            Menu::Files => ("file-rows", "file-menu"),
            Menu::Engine | Menu::Limits => ("agent-rows", "agent-menu"),
        };
        let list = v_flex()
            .id("menu")
            .occlude()
            .absolute()
            .left_0()
            .w(px(300.))
            .p_1()
            .gap_1()
            .text_sm()
            .rounded(cx.theme().radius * 1.5)
            .border_1()
            .border_color(border)
            .bg(cx.theme().popover)
            .shadow_lg()
            .on_hover(cx.listener(|this, over: &bool, _, cx| this.point_at_menu(*over, cx)))
            .child(
                h_flex()
                    .id("menu-tabs")
                    .overflow_x_scroll()
                    .gap_1()
                    .text_xs()
                    .children(tabs),
            )
            .child(
                v_flex()
                    .id((list_id, chosen))
                    .h(px(168.))
                    .overflow_y_scroll()
                    .children(rows)
                    .children(note.map(|note| div().px_2().py_1().text_color(muted).child(note))),
            )
            .child(
                h_flex()
                    .pt_1()
                    .justify_between()
                    .text_xs()
                    .border_t_1()
                    .border_color(border)
                    .children(last),
            )
            .with_animation(
                motion,
                Animation::new(ENTER).with_easing(ease_out_quint()),
                |this, delta| this.opacity(delta).bottom(px(20. + delta * 6.)),
            );
        deferred(list)
    }

    fn folder_rows(
        &self,
        area: usize,
        cx: &mut Context<Self>,
    ) -> (Vec<Stateful<Div>>, Option<&'static str>) {
        let muted = cx.theme().muted_foreground;
        let current = self.folder();
        let usual = self.shelf.areas.get(area).and_then(|a| a.folder.as_ref());
        let folders = self.folder_choices().get(area);
        let folders = folders.map_or(&[][..], |(_, folders)| folders);
        let rows = folders.iter().enumerate().map(|(ix, folder)| {
            let name = folder_name(folder);
            let twin = folders
                .iter()
                .any(|f| f != folder && folder_name(f) == name);
            let parent = folder.parent().filter(|_| twin).map(folder_name);
            let on = current == Some(folder);
            let path = folder.clone();
            menu_row(("folder-row", ix), &name, cx)
                .child(div().min_w_0().truncate().child(name))
                .children(parent.map(|parent| {
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(muted)
                        .child(parent)
                }))
                .child(div().flex_1())
                .when(usual == Some(folder), |this| {
                    let mark = div().flex_shrink_0().text_xs().text_color(muted);
                    this.child(mark.child(to_user::USUAL_FOLDER))
                })
                .when(on, |this| this.child(Icon::new(IconName::Check).small()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.choose_folder(path.clone(), cx)
                }))
        });
        let rows: Vec<_> = rows.collect();
        let note = rows.is_empty().then_some(to_user::NO_FOLDER);
        (rows, note)
    }

    fn file_rows(
        &self,
        column: usize,
        cx: &mut Context<Self>,
    ) -> (Vec<Stateful<Div>>, Option<&'static str>) {
        if self.settings.file_folders.is_empty() {
            return (Vec::new(), Some(to_user::NO_FILE_FOLDERS));
        }
        let Some((_, files)) = self.recent_files().and_then(|folders| folders.get(column)) else {
            return (Vec::new(), Some(to_user::READING_FILES));
        };
        let rows = files.iter().flatten().enumerate().map(|(ix, file)| {
            let name = attach::name(file);
            let picked = self.is_picked(file);
            let (path, tip) = (file.clone(), SharedString::from(name.clone()));
            menu_row(("file-row", ix), &name, cx)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_ellipsis_middle()
                        .child(name),
                )
                .when(picked, |this| {
                    this.child(Icon::new(IconName::Check).small())
                })
                .when(tip.chars().count() > 30, |this| {
                    this.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_file(path.clone(), cx)
                }))
        });
        let note = match files {
            None => Some(to_user::FOLDER_UNREADABLE),
            Some(files) => files.is_empty().then_some(to_user::NO_FILES),
        };
        (rows.collect(), note)
    }

    fn composer_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.selected_job().is_some_and(Job::is_running);
        let empty = self.typed(cx).is_empty();
        let attached: Vec<_> = self
            .attached
            .iter()
            .map(|file| {
                let gone = file.clone();
                let remove = Button::new(SharedString::from(format!("detach-{}", file.display())))
                    .xsmall()
                    .icon(IconName::Close)
                    .tooltip(to_user::DETACH)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.detach(&gone, cx)
                    }));
                div()
                    .relative()
                    .child(attachment("attached", file, cx))
                    .child(div().absolute().top_1().right_1().child(remove))
            })
            .collect();
        let mine = self
            .watches
            .iter()
            .filter(|w| Some(&w.job) == self.selected.as_ref());
        let watches: Vec<_> = mine
            .map(|watch| {
                let id = watch.id.clone();
                let muted = cx.theme().muted_foreground;
                h_flex()
                    .gap_2()
                    .text_sm()
                    .text_color(muted)
                    .child(breathing_dot(
                        SharedString::from(format!("watch-{id}")),
                        provider_color(watch.agent),
                    ))
                    .child(div().min_w_0().truncate().child(watch.reason.clone()))
                    .child(
                        div()
                            .flex_shrink_0()
                            .child(format!("· {}", to_user::watch_pace(watch))),
                    )
                    .child(
                        Button::new(SharedString::from(format!("end-{id}")))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .tooltip(to_user::STOP_WATCHING)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.stop_watching(&id, cx)),
                            ),
                    )
            })
            .collect();
        let this = cx.entity().downgrade();
        let over = !empty && self.hands_over(&self.picks().targets);
        let answers = self.selected_job().into_iter().flat_map(|job| &job.turns);
        let answers = answers.flat_map(|turn| &turn.answers);
        let working = answers.filter(|a| a.status == AnswerStatus::Running);
        let working: Vec<_> = working.map(|a| a.provider).collect();
        let heard = self.selected.as_ref().is_some_and(|id| self.is_heard(id));
        let board = self.selected_job().is_some_and(|job| job.swarm.is_some());
        let (label, tip) = match (busy, over) {
            _ if board => (to_user::WRITE_ON_BOARD, "Enter".into()),
            _ if self.crew().is_some() => (to_user::START_SWARM, "Enter".into()),
            (_, true) => (
                to_user::HAND_OVER,
                to_user::let_go_on(&working, &self.picks().targets),
            ),
            (true, false) if heard => (to_user::SAY_NOW, to_user::ENTER_SAYS_NOW.into()),
            (true, false) => (to_user::SAY_AFTER, to_user::ENTER_SAYS_AFTER.into()),
            (false, false) => (to_user::SEND, "Enter".into()),
        };
        let engine = !board && self.crew().is_none();
        let narrow = self.wide < super::halves::NARROW;
        let tight = self.wide < 420. && engine && !busy;
        let hint = (busy && !empty && !board).then(|| SharedString::from(tip.clone()));
        let send = Button::new("send")
            .primary()
            .small()
            .w_full()
            .label(label)
            .tooltip(tip)
            .disabled(empty)
            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)));
        let stop = stop_button("stop", cx)
            .on_click(cx.listener(|this, _, _, cx| this.stop(to_user::STOP, cx)));
        let write = Textarea::new(&self.composer).appearance(false);
        let write = write.on_paste(move |item, _, cx| {
            this.update(cx, |this, cx| this.paste(item, cx))
                .unwrap_or(false)
        });
        // Its place is kept while it is hidden, so nothing moves when typing begins.
        let park = div().relative().flex_shrink_0().w(px(PARK_WIDE)).h_0();
        let park = park.when(!empty, |this| {
            let button = Button::new("park").ghost().small().w_full();
            let button = button.label(to_user::PARK).tooltip("⌘K");
            let button =
                button.on_click(cx.listener(|this, _, window, cx| this.defer_message(window, cx)));
            this.child(div().absolute().top_1p5().left_0().right_0().child(button))
        });
        let waiting: Vec<_> = self
            .selected_job()
            .into_iter()
            .flat_map(|job| {
                let hint = match self.is_heard(&job.id) {
                    true => to_user::SOON_READ,
                    false => to_user::WAITS_ITS_TURN,
                };
                job.queue.iter().map(move |text| (text, hint))
            })
            .enumerate()
            .map(|(ix, (text, hint))| said(&format!("waiting-{ix}"), text, Some(hint), cx))
            .collect();
        let waiting = (!waiting.is_empty()).then(|| {
            let waiting = v_flex().w_full().gap_2().max_h(px(240.)).children(waiting);
            scroll_box("waiting", waiting.debug_selector(|| "waiting".into()))
        });
        v_flex()
            .w_full()
            .max_w(px(868.))
            .relative()
            .mx_auto()
            .flex_shrink_0()
            .px_6()
            .py_5()
            .gap_2()
            .children(hint.map(|hint| {
                let hint = div()
                    .absolute()
                    .bottom_0p5()
                    .right_6()
                    .text_xs()
                    .child(hint);
                hint.text_color(cx.theme().muted_foreground)
            }))
            .children(waiting)
            .children(watches)
            .when_some(self.notice.clone(), |this, notice| {
                this.child(
                    h_flex()
                        .gap_2()
                        .text_sm()
                        .child(div().flex_1().min_w_0().child(notice))
                        .child(
                            Button::new("dismiss")
                                .ghost()
                                .xsmall()
                                .label(to_user::CLOSE)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.notice = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(
                v_flex()
                    .w_full()
                    .p_3()
                    .gap_2()
                    .rounded(cx.theme().radius * 2.)
                    .border_1()
                    .border_color(match self.is_split() && self.in_use {
                        true => cx.theme().foreground.opacity(0.35),
                        false => cx.theme().border,
                    })
                    .children(self.crew_view(cx))
                    .children(self.board_target(cx))
                    .when(!attached.is_empty(), |this| {
                        this.child(h_flex().flex_wrap().gap_2().children(attached))
                    })
                    .child(
                        h_flex()
                            .items_start()
                            .child(div().flex_1().min_w_0().child(write))
                            .child(park),
                    )
                    .child(
                        h_flex()
                            .relative()
                            .flex_wrap()
                            .gap_1()
                            .when(!board, |this| this.child(self.folder_button(cx)))
                            .child(self.attach_button(cx))
                            .children(self.crew_button(cx))
                            .child(
                                h_flex()
                                    .ml_auto()
                                    .gap_1()
                                    .when(narrow, |this| this.w_full().flex_wrap().justify_end())
                                    .when(narrow && engine, |this| {
                                        let engine = self.engine_button(busy, cx);
                                        let engine = h_flex().mr_auto().gap_1().child(engine);
                                        this.child(engine.child(self.limits_button(cx)))
                                    })
                                    .when(busy, |this| this.child(stop))
                                    .when(!narrow && engine, |this| {
                                        this.child(self.limits_button(cx))
                                            .child(self.engine_button(busy, cx))
                                    })
                                    .child(
                                        div()
                                            .debug_selector(|| "send".into())
                                            .flex_shrink_0()
                                            .w(px(if tight { 96. } else { 112. }))
                                            .child(send),
                                    ),
                            ),
                    ),
            )
    }
}

impl Workspace {
    pub(super) fn chat_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let tray = self
            .dragging
            .clone()
            .filter(|_| self.in_use)
            .and_then(|drag| self.drop_tray(&drag, cx));
        let prompt = match self.crew() {
            Some(_) => to_user::SWARM_GOAL,
            None => to_user::PROMPT,
        };
        if self.prompt_shown != prompt {
            self.prompt_shown = prompt;
            self.composer.update(cx, |state, cx| {
                state.set_placeholder(prompt, window, cx);
            });
        }
        // Once is enough.
        let toast = match self.in_use {
            true => self.toast_view(cx),
            false => None,
        };
        v_flex()
            .size_full()
            .relative()
            .child(self.top_bar(cx))
            .child(
                v_flex()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.desk(window, cx))
                    .children(toast),
            )
            .child(match (tray, self.question().cloned()) {
                (Some(tray), _) => tray,
                (None, Some(question)) => self.question_card(&question, cx).into_any_element(),
                (None, None) => self.composer_bar(cx).into_any_element(),
            })
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let staged = self.stage_focus.is_focused(window);
        let covered = self.page_is_open() || self.question().is_some();
        let writing = self.composer.focus_handle(cx).is_focused(window);
        let resting = self.desk_focus.is_focused(window);
        let listed = self.rail_focus.is_focused(window);
        if !listed && self.naming.is_none() {
            self.navigating = false;
        }
        if self.stage.is_some() {
            if !staged {
                self.stage_focus.focus(window, cx);
            }
        } else if covered {
            if staged || writing {
                self.desk_focus.focus(window, cx);
            }
        } else if staged
            || resting
            || self.refocus
            || self.writes_elsewhere(window, cx)
            || (listed && !self.navigating)
        {
            self.composer
                .update(cx, |state, cx| state.focus(window, cx));
        }
        self.refocus = false;
        self.step_folds(window);
        if !cx.has_active_drag() {
            self.dragging = None;
        }
        self.tidy_toasts();
        let full = f32::from(window.viewport_size().width) - RAIL;
        self.wide = if self.is_split() { full / 2. } else { full };
        let settings = self.settings_page.as_ref();
        let settings = settings.map(|(page, _)| page.clone().into_any_element());
        let notes = self.notes_page.as_ref();
        let notes = notes.map(|(page, _)| page.clone().into_any_element());
        let main = match settings.or(notes) {
            Some(page) => div()
                .relative()
                .size_full()
                .child(page)
                .children(self.toast_view(cx))
                .into_any_element(),
            None => {
                let chats = match self.is_split() {
                    true => self.halves_view(window, cx),
                    false => self.chat_view(window, cx),
                };
                let pill = match self.is_split() {
                    true => None,
                    false => self.pill(cx),
                };
                div()
                    .relative()
                    .size_full()
                    .child(chats)
                    .children(pill)
                    .child(self.recents_view(window, cx))
                    .into_any_element()
            }
        };
        div()
            .track_focus(&self.desk_focus)
            .relative()
            .size_full()
            .pl(px(RAIL))
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_mouse_move(cx.listener(|this, event, _, cx| this.mouse_over_rail(false, event, cx)))
            .child(canvas(|_, _, _| {}, {
                let this = cx.entity().downgrade();
                move |_, _, window, _| {
                    let near = this.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase == DispatchPhase::Capture {
                            // Files dragged from other apps also arrive as mouse moves.
                            if !cfg!(feature = "driver")
                                && !window.is_window_active()
                                && !cx.has_active_drag()
                            {
                                cx.stop_propagation();
                                return;
                            }
                            near.update(cx, |this, cx| this.mouse_near_edge(event, window, cx))
                                .ok();
                        }
                    });
                    window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble {
                            this.update(cx, |this, cx| this.mouse_left(cx)).ok();
                        }
                    });
                }
            }))
            .on_action(cx.listener(|this, _: &NewJob, window, cx| this.new_job(window, cx)))
            .on_action(
                cx.listener(|this, _: &ToggleSplit, window, cx| this.toggle_split(window, cx)),
            )
            .on_action(cx.listener(|this, _: &OtherHalf, _, cx| {
                if !this.page_is_open() {
                    this.turn_to_other(cx)
                }
            }))
            .on_action(
                cx.listener(|this, _: &NextWaiting, window, cx| this.next_waiting(window, cx)),
            )
            .on_action(cx.listener(|this, _: &PreviousJob, window, cx| this.step(-1, window, cx)))
            .on_action(cx.listener(|this, _: &NextJob, window, cx| this.step(1, window, cx)))
            .on_action(
                cx.listener(|this, _: &OpenSettings, window, cx| this.open_settings(window, cx)),
            )
            .on_action(cx.listener(|this, _: &StopAnswers, _, cx| this.stop("⌘.", cx)))
            .on_action(
                cx.listener(|this, _: &ToggleClaude, _, cx| {
                    this.toggle_target(Provider::Claude, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ToggleChatgpt, _, cx| {
                this.toggle_target(Provider::Chatgpt, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ToggleGemini, _, cx| {
                    this.toggle_target(Provider::Gemini, cx)
                }),
            )
            .drag_over::<ExternalPaths>(|this, _, _, cx| this.bg(cx.theme().secondary))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                let middle = (window.viewport_size().width + px(RAIL)) / 2.;
                this.turn_to(window.mouse_position().x >= middle, cx);
                this.take_in(paths.paths(), cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleLimits, _, cx| this.toggle_limits(cx)))
            .on_action(cx.listener(|this, _: &ToTheEnd, _, cx| this.go_to_end(cx)))
            .on_action(cx.listener(|this, _: &PickFiles, _, cx| this.pick_files(cx)))
            .on_action(cx.listener(|this, _: &ToggleList, window, cx| this.toggle_list(window, cx)))
            .on_action(cx.listener(|this, _: &ListUp, _, cx| this.move_cursor(-1, cx)))
            .on_action(cx.listener(|this, _: &ListDown, window, cx| this.cursor_down(window, cx)))
            .on_action(cx.listener(|this, _: &ResultDown, _, cx| this.step_result(1, cx)))
            .on_action(cx.listener(|this, _: &ResultUp, _, cx| this.step_result(-1, cx)))
            .on_action(cx.listener(|this, _: &ListIn, _, cx| this.cursor_in(cx)))
            .on_action(cx.listener(|this, _: &ListOut, _, cx| this.cursor_out(cx)))
            .on_action(
                cx.listener(|this, _: &ListOpen, window, cx| this.activate_cursor(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ListNextArea, _, cx| this.step_area(1, cx)))
            .on_action(cx.listener(|this, _: &ListPreviousArea, _, cx| this.step_area(-1, cx)))
            .on_action(cx.listener(|this, _: &ListHold, _, cx| this.hold(cx)))
            .on_action(cx.listener(|this, _: &ListPutDown, _, cx| this.drop_held(cx)))
            .on_action(cx.listener(|this, _: &ListRaise, _, cx| this.move_row(-1, cx)))
            .on_action(cx.listener(|this, _: &ListLower, _, cx| this.move_row(1, cx)))
            .on_action(cx.listener(|this, _: &ListAreaLeft, _, cx| this.move_area_by(-1, cx)))
            .on_action(cx.listener(|this, _: &ListAreaRight, _, cx| this.move_area_by(1, cx)))
            .on_action(
                cx.listener(|this, _: &ListRename, window, cx| this.rename_cursor(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ListNew, window, cx| this.new_job_at_cursor(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ListPin, _, cx| this.pin_cursor(cx)))
            .on_action(cx.listener(|this, _: &ListTrash, window, cx| this.trash_cursor(window, cx)))
            .on_action(cx.listener(|this, _: &RenameArea, window, cx| {
                let id = this.shelf.current().id.clone();
                this.rename(Naming::Area(id), window, cx)
            }))
            .on_action(cx.listener(|this, _: &NewProject, window, cx| this.new_project(window, cx)))
            .on_action(cx.listener(|this, _: &NewArea, window, cx| this.new_area(window, cx)))
            .on_action(cx.listener(|this, _: &FindJob, window, cx| this.find_job(window, cx)))
            .on_action(cx.listener(|this, _: &Escape, window, cx| this.escape(window, cx)))
            .on_action(cx.listener(|this, _: &TrashJob, window, cx| {
                if let Some(id) = this.selected.clone() {
                    this.trash(&id, window, cx);
                }
            }))
            .on_action(
                cx.listener(|this, _: &RestoreJob, window, cx| this.restore_last(window, cx)),
            )
            .on_action(cx.listener(|this, _: &DenyAction, _, cx| this.answer_question(false, cx)))
            .on_action(cx.listener(|this, _: &SaveAnswer, _, cx| this.save_focused(cx)))
            .on_action(cx.listener(|this, _: &CopyAnswer, _, cx| this.copy_focused(cx)))
            .on_action(cx.listener(|this, _: &RetryAnswer, _, cx| this.retry_failed(cx)))
            .on_action(cx.listener(|this, _: &MergeAnswers, _, cx| this.merge_focused(cx)))
            .on_action(cx.listener(|this, _: &CheckWithClaude, _, cx| {
                this.check_focused(Provider::Claude, cx)
            }))
            .on_action(cx.listener(|this, _: &CheckWithChatgpt, _, cx| {
                this.check_focused(Provider::Chatgpt, cx)
            }))
            .on_action(cx.listener(|this, _: &CheckWithGemini, _, cx| {
                this.check_focused(Provider::Gemini, cx)
            }))
            .on_action(cx.listener(|this, _: &AskHelper, window, cx| this.ask_helper(window, cx)))
            .on_action(cx.listener(|this, _: &LaterReminder, _, cx| this.put_off(false, cx)))
            .on_action(cx.listener(|this, _: &DropReminder, _, cx| this.put_off(true, cx)))
            .on_action(cx.listener(|this, _: &ToggleStage, _, cx| this.toggle_stage(cx)))
            .on_action(
                cx.listener(|this, _: &ArrowLeft, window, cx| this.arrow_picture(-1, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ArrowRight, window, cx| this.arrow_picture(1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &PreviousPicture, _, cx| this.step_stage(-1, cx)))
            .on_action(cx.listener(|this, _: &NextPicture, _, cx| this.step_stage(1, cx)))
            .on_action(cx.listener(|this, _: &PickFolder, _, cx| this.pick_folder(cx)))
            .on_action(cx.listener(|this, _: &ShowKeys, _, cx| {
                this.show_keys = !this.show_keys;
                cx.notify();
            }))
            .on_modifiers_changed(cx.listener(|this, event: &ModifiersChangedEvent, _, cx| {
                this.modifiers_changed(event.modifiers, cx)
            }))
            .on_action(cx.listener(|this, _: &AllowAction, _, cx| this.answer_question(true, cx)))
            .on_action(
                cx.listener(|this, _: &ParkThought, window, cx| this.defer_message(window, cx)),
            )
            .on_action(cx.listener(|this, _: &PreviousTurn, _, cx| this.step_turn(-1, cx)))
            .on_action(cx.listener(|this, _: &EarlierTurn, _, cx| this.arrow_turn(-1, cx)))
            .on_action(cx.listener(|this, _: &LaterTurn, _, cx| this.arrow_turn(1, cx)))
            .on_action(
                cx.listener(|this, _: &EarlierJob, window, cx| this.arrow_job(-1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &LaterJob, window, cx| this.arrow_job(1, window, cx)))
            .on_action(cx.listener(|this, _: &NextTurn, _, cx| this.step_turn(1, cx)))
            .on_action(cx.listener(|this, _: &OpenFirst, window, cx| this.pick(0, window, cx)))
            .on_action(cx.listener(|this, _: &OpenSecond, window, cx| this.pick(1, window, cx)))
            .on_action(cx.listener(|this, _: &OpenThird, window, cx| this.pick(2, window, cx)))
            .child(div().size_full().child(main))
            .child(self.rail(window, cx))
            .children(self.stage_view(window, cx))
            .when(self.searching, |this| this.child(self.search_view(cx)))
            .when(self.show_keys, |this| this.child(self.key_sheet(cx)))
    }
}
