//! What tools are sent and give back, as names and values.
use super::{
    view::{output_view, words},
    *,
};
use crate::shown::{self, Mark, Told};
use gpui_kit::{
    component::{ActiveTheme as _, h_flex, v_flex},
    prelude::FluentBuilder as _,
};
use serde_json::Value;

const NAME: f32 = 132.;
/// Longer values get lines of their own.
const SHORT: usize = 160;
const INDENT: f32 = 13.;

/// The called tool and what it was sent.
pub(super) fn call_view(id: &str, detail: &str, cx: &App) -> Option<Div> {
    let (name, input) = detail.split_once('\n')?;
    let (server, tool) = name.split_once('/')?;
    if name.contains(' ') || tool.contains('/') {
        return None;
    }
    let sent = match input.trim() {
        "null" | "{}" => None,
        input if matches!(shown::told(input).first(), Some(Told::Fields(_))) => {
            Some(output_view(id.to_string(), input, cx))
        }
        _ => return None,
    };
    let name = words(format!("{id}-name"), format!("{server} · {tool}"));
    let view = v_flex()
        .gap_2()
        .child(title(name, cx))
        .when_some(sent, |this, sent| {
            this.child(title(to_user::SENT, cx)).child(sent)
        });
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

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(fields) => fields.is_empty(),
        _ => false,
    }
}

fn plain(value: &Value) -> String {
    match value {
        Value::String(text) if !is_empty(value) => text.clone(),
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
            let rows = fields.iter().enumerate();
            let rows = rows
                .map(|(ix, (name, value))| field(&format!("{id}-{ix}"), name, value, depth, cx));
            v_flex().w_full().gap_1().children(rows).into_any_element()
        }
        Value::Array(items) => {
            let rows = items.iter().enumerate().map(|(ix, item)| {
                let apart = ix > 0 && !is_single(item);
                div()
                    .w_full()
                    .when(apart, |this| {
                        this.pt_2().border_t_1().border_color(cx.theme().border)
                    })
                    .child(value_view(&format!("{id}-{ix}"), item, depth, cx))
            });
            let close = items.iter().all(is_single);
            v_flex()
                .w_full()
                .gap(px(if close { 2. } else { 8. }))
                .children(rows)
                .into_any_element()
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
