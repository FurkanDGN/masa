//! What tools are sent and give back, as names and values.
use super::{
    unfold::{self, unfold},
    view::{output_view, turning_arrow, words},
    *,
};
use crate::shown::{self, Mark, Told, is_empty};
use gpui_kit::{
    component::{ActiveTheme as _, Sizable as _, h_flex, v_flex},
    prelude::FluentBuilder as _,
};
use serde_json::Value;

const NAME: f32 = 132.;
/// Longer values get lines of their own.
const SHORT: usize = 160;
const INDENT: f32 = 13.;
/// Longer lists end with a line that opens the rest.
const MANY: usize = 12;

/// The called tool and what it was sent.
pub(super) fn call_view(id: &str, detail: &str, cx: &App) -> Option<Div> {
    let (name, input) = detail.split_once('\n')?;
    let (server, tool) = name.split_once('/')?;
    if name.contains(' ') || tool.contains('/') {
        return None;
    }
    let sent = match input.trim() {
        "null" | "{}" => None,
        input => match shown::told(input).as_slice() {
            [Told::Fields(value)] if is_brief(value) => Some(
                Fold::new(format!("{id}-sent"), value.clone())
                    .named(to_user::SENT, brief(value))
                    .into_any_element(),
            ),
            [Told::Fields(_), ..] => {
                let sent = output_view(id.to_string(), input, cx);
                let name = title(to_user::SENT, cx);
                Some(v_flex().gap_2().child(name).child(sent).into_any_element())
            }
            _ => return None,
        },
    };
    let name = words(format!("{id}-name"), format!("{server} · {tool}"));
    let view = v_flex().gap_2().child(title(name, cx)).children(sent);
    Some(view)
}

pub(super) fn title(text: impl IntoElement, cx: &App) -> Div {
    div()
        .font_family(cx.theme().font_family.clone())
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

pub(super) fn fields_view(id: &str, value: &Value, cx: &App) -> Div {
    div()
        .w_full()
        .font_family(cx.theme().font_family.clone())
        .text_sm()
        .child(value_view(id, value, 0, cx))
}

/// Many records, a line for each.
pub(super) fn record_view(id: &str, value: &Value, cx: &App) -> Div {
    let (mut line, mut names) = (String::new(), Vec::new());
    for (name, value) in value.as_object().into_iter().flatten() {
        if !line.is_empty() {
            line.push_str("   ");
        }
        let start = line.len();
        line.push_str(name);
        names.push((start..line.len(), dim(cx)));
        line.push(' ');
        line.push_str(&plain(value));
    }
    div()
        .w_full()
        .py_0p5()
        .text_color(cx.theme().foreground)
        .child(words(id.to_string(), line).highlights(names))
}

fn dim(cx: &App) -> HighlightStyle {
    HighlightStyle::color(cx.theme().muted_foreground)
}

fn plain(value: &Value) -> String {
    match value {
        empty if is_empty(empty) => to_user::EMPTY.into(),
        Value::Bool(on) => to_user::yes_or_no(*on).into(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn is_single(value: &Value) -> bool {
    is_empty(value) || !matches!(value, Value::Object(_) | Value::Array(_))
}

fn value_view(id: &str, value: &Value, depth: u8, cx: &App) -> AnyElement {
    match value {
        empty if is_empty(empty) => div()
            .text_color(cx.theme().muted_foreground)
            .child(words(id.to_string(), plain(empty)))
            .into_any_element(),
        Value::Object(fields) => {
            let (told, rest) = shown::telling(fields);
            let rows = told
                .into_iter()
                .map(|(name, value)| field(&format!("{id}-{name}"), name, value, depth, cx));
            let rest = (!rest.is_empty()).then(|| {
                let line = to_user::more_fields(rest.len());
                let rest = rest.into_iter().map(|(name, v)| (name.clone(), v.clone()));
                Fold::new(format!("{id}-rest"), Held::Fields(rest.collect())).line(line)
            });
            let rows = v_flex().w_full().gap_1().children(rows).children(rest);
            rows.into_any_element()
        }
        Value::Array(items) => {
            let (few, rest) = items.split_at(items.len().min(MANY));
            let alone = items.len() == 1;
            let rows = few.iter().enumerate().map(|(ix, item)| {
                let id = format!("{id}-{ix}");
                let line = match alone {
                    true => String::new(),
                    false => shown::headline(item),
                };
                match item.is_object() && !line.is_empty() {
                    true => Fold::new(id, item.clone()).line(line).into_any_element(),
                    false => value_view(&id, item, depth, cx),
                }
            });
            let rest = (!rest.is_empty()).then(|| {
                let line = to_user::more_items(rest.len());
                Fold::new(format!("{id}-rest"), Value::Array(rest.to_vec())).line(line)
            });
            let rows = v_flex().w_full().gap_0p5().children(rows).children(rest);
            rows.into_any_element()
        }
        Value::String(text) => match shown::held(text) {
            Some(inner) => value_view(id, &inner, depth, cx),
            None => text_view(id, text, cx),
        },
        other => words(id.to_string(), plain(other)).into_any_element(),
    }
}

fn text_view(id: &str, text: &str, cx: &App) -> AnyElement {
    let (text, marks) = shown::marked(text);
    let marks = marks.into_iter().map(|(at, mark)| {
        let style = match mark {
            Mark::Bold => HighlightStyle {
                font_weight: Some(FontWeight::SEMIBOLD),
                ..HighlightStyle::default()
            },
            Mark::Code => HighlightStyle::color(cx.theme().cyan),
        };
        (at, style)
    });
    let marks: Vec<_> = marks.collect();
    words(id.to_string(), text)
        .highlights(marks)
        .into_any_element()
}

fn field(id: &str, name: &str, value: &Value, depth: u8, cx: &App) -> Div {
    let singles = |items: &Vec<Value>| {
        // A comma inside a value would read as two values.
        let all = !items.is_empty()
            && items
                .iter()
                .all(|one| is_single(one) && !plain(one).contains(','));
        let all = all.then(|| items.iter().map(plain).collect::<Vec<_>>().join(", "));
        all.filter(|line| fits(line)).map(Value::String)
    };
    let joined = value.as_array().and_then(singles);
    let value = joined.as_ref().unwrap_or(value);
    let beside = match value {
        Value::String(text) => fits(text) && shown::held(text).is_none(),
        value => is_single(value),
    };
    let nested = match value {
        Value::String(text) => shown::held(text).is_some(),
        value => !is_single(value),
    };
    if let Value::Object(fields) = value
        && fields.len() > 2
        && !shown::headline(value).is_empty()
        && !matches!(name, "fields" | "payload" | "data")
    {
        let fold = Fold::new(id.to_string(), value.clone());
        let line = shown::headline(value);
        return div().w_full().child(fold.named(name.to_string(), line));
    }
    let label = words(format!("{id}-name"), name.to_string());
    let label = div().text_color(cx.theme().muted_foreground).child(label);
    let value = value_view(id, value, depth + u8::from(nested), cx);
    // Values stay in one column however deep their names are.
    let width = (NAME - INDENT * f32::from(depth)).max(NAME / 2.);
    match beside {
        true => h_flex()
            .w_full()
            .items_start()
            .gap_3()
            .child(label.w(px(width)).flex_shrink_0())
            .child(div().flex_1().min_w_0().child(value)),
        false => v_flex().w_full().gap_0p5().child(label).child(
            div()
                .w_full()
                .when(nested, |this| {
                    this.pl(px(INDENT - 1.))
                        .border_l_1()
                        .border_color(cx.theme().border)
                })
                .child(value),
        ),
    }
}

fn fits(text: &str) -> bool {
    !text.trim().contains('\n') && text.chars().count() <= SHORT
}

fn is_brief(value: &Value) -> bool {
    let fields = value.as_object();
    fields.is_some_and(|fields| fields.values().all(|v| is_single(v) && fits(&plain(v))))
}

fn brief(value: &Value) -> String {
    let fields = value.as_object().into_iter().flatten();
    let fields: Vec<_> = fields
        .map(|(name, v)| format!("{name} {}", plain(v)))
        .collect();
    fields.join(" · ")
}

enum Held {
    One(Value),
    Fields(Vec<(String, Value)>),
}

impl From<Value> for Held {
    fn from(value: Value) -> Self {
        Held::One(value)
    }
}

/// A line that opens to everything behind it.
#[derive(IntoElement)]
struct Fold {
    id: String,
    name: Option<SharedString>,
    line: SharedString,
    held: Held,
}

impl Fold {
    fn new(id: String, held: impl Into<Held>) -> Self {
        Self {
            id,
            name: None,
            line: SharedString::default(),
            held: held.into(),
        }
    }

    fn line(mut self, line: impl Into<SharedString>) -> Self {
        self.line = line.into();
        self
    }

    fn named(mut self, name: impl Into<SharedString>, line: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self.line(line)
    }
}

impl RenderOnce for Fold {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id;
        let state = window.use_keyed_state(SharedString::from(format!("{id}-open")), cx, |_, _| {
            (false, None::<unfold::Move>)
        });
        let (open, out) = {
            let (open, way) = state.read(cx);
            (*open, unfold::share(*open, way.as_ref()))
        };
        let (muted, border) = (cx.theme().muted_foreground, cx.theme().border);
        let quiet = self.name.is_none() && matches!(self.held, Held::Fields(_));
        let arrow = turning_arrow(format!("{id}-arrow"), open, |arrow| arrow.xsmall());
        let line = h_flex()
            .id(SharedString::from(format!("{id}-line")))
            .debug_selector({
                let id = id.clone();
                move || format!("fold-{id}")
            })
            .role(Role::Button)
            .w_full()
            .gap_1()
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .font_family(cx.theme().font_family.clone())
            .text_sm()
            .hover(|this| this.bg(cx.theme().accent))
            .child(div().text_color(muted).child(arrow))
            .children(
                self.name
                    .map(|name| div().flex_shrink_0().pr_1().text_color(muted).child(name)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(quiet, |this| this.text_color(muted))
                    .child(self.line),
            )
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                state.update(cx, |(open, way), cx| {
                    *open = !*open;
                    *way = unfold::turn(*open, way.as_ref(), cx);
                    cx.notify();
                })
            });
        let whole = (out > 0.).then(|| {
            let inner = format!("{id}-in");
            let inside =
                match &self.held {
                    Held::One(value) => value_view(&inner, value, 1, cx),
                    Held::Fields(fields) => v_flex()
                        .w_full()
                        .gap_1()
                        .children(fields.iter().map(|(name, value)| {
                            field(&format!("{inner}-{name}"), name, value, 1, cx)
                        }))
                        .into_any_element(),
                };
            let inside = div()
                .ml(px(6.))
                .pl(px(INDENT - 1.))
                .border_l_1()
                .border_color(border)
                .font_family(cx.theme().font_family.clone())
                .text_sm()
                .child(inside);
            unfold(
                format!("{id}-unfold"),
                out,
                div().w_full().py_1().child(inside),
            )
        });
        v_flex().w_full().child(line).children(whole)
    }
}
