use super::{
    view::{dot, provider_color},
    *,
};
use crate::texts::to_user;
use gpui_kit::{
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _, button::Button,
        button::ButtonVariants as _, h_flex, v_flex,
    },
    prelude::FluentBuilder as _,
};

const ARRIVE: Duration = Duration::from_millis(180);
const FILL: Duration = Duration::from_millis(700);
const SIZE: f32 = 20.;
const STROKE: f32 = 2.5;
/// Empty part between two arcs, in radians.
const GAP: f32 = 0.5;
const WIDTH: f32 = 400.;

struct Arc {
    left: f32,
    color: Hsla,
}

impl Workspace {
    /// How full the limit is that will stop this agent first.
    pub(super) fn fullest(&self, provider: Provider) -> Option<u32> {
        let limits = self.limits.get(&provider)?.as_ref().ok()?;
        let now = now_millis() / 1000;
        let current = limits.iter().filter(|l| l.resets.is_none_or(|at| at > now));
        let used = current.map(|l| l.used).max();
        used.or((!limits.is_empty()).then_some(0))
    }

    fn limit_color(&self, provider: Provider, used: u32, cx: &App) -> Hsla {
        match used >= NEARLY_FULL {
            true => cx.theme().danger,
            false => provider_color(provider),
        }
    }

    pub(super) fn limits_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let open = self.menu() == Some(Menu::Limits);
        let here = Provider::ALL.into_iter().filter(|p| self.has_agent(*p));
        let arcs = here.map(|provider| {
            let used = self.fullest(provider);
            Arc {
                left: used.map_or(0., |used| left_of(used) as f32 / 100.),
                color: self.limit_color(provider, used.unwrap_or(0), cx),
            }
        });
        let arcs: Vec<_> = arcs.collect();
        let writer = self.picks().targets.first().copied();
        let used = writer.and_then(|writer| Some((writer, self.fullest(writer)?)));
        let known = self.limits.len();
        let track = cx.theme().foreground.opacity(0.26);
        let ring = div().size(px(SIZE)).flex_shrink_0().with_animation(
            ("limits-fill", known),
            Animation::new(FILL).with_easing(ease_out_quint()),
            move |this, delta| {
                let arcs = arcs.iter().map(|arc| Arc {
                    left: arc.left * delta,
                    color: arc.color,
                });
                this.child(ring(arcs.collect(), track))
            },
        );
        let button = Button::new("limits")
            .ghost()
            .small()
            .rounded(px(999.))
            .selected(open)
            .child(
                h_flex()
                    .gap_1p5()
                    .child(ring)
                    .children(used.map(|(writer, used)| {
                        let full = used >= NEARLY_FULL;
                        div()
                            .text_color(match full {
                                true => self.limit_color(writer, used, cx),
                                false => cx.theme().muted_foreground,
                            })
                            .child(format!("%{}", left_of(used)))
                    })),
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle_limits(cx)));
        div()
            .id("limits-place")
            .debug_selector(|| "limits".into())
            .relative()
            .flex_shrink_0()
            .on_hover(
                cx.listener(|this, over: &bool, _, cx| {
                    this.point_at_button(Menu::Limits, *over, cx)
                }),
            )
            .child(button)
            .when(open, |this| this.child(self.limits_menu(cx)))
    }

    pub(super) fn toggle_limits(&mut self, cx: &mut Context<Self>) {
        match self.menu == Some(Menu::Limits) && self.menu_held {
            true => self.close_menu(),
            false => {
                if self.menu != Some(Menu::Limits) {
                    self.open_menu(Menu::Limits, cx);
                }
                self.menu_held = true;
            }
        }
        cx.notify();
    }

    fn limits_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let here = Provider::ALL.into_iter().filter(|p| self.has_agent(*p));
        let agents: Vec<_> = here.map(|provider| self.limits_of(provider, cx)).collect();
        let menu = v_flex()
            .id("limits-menu")
            .debug_selector(|| "limits-menu".into())
            .occlude()
            .w(px(WIDTH.min(self.wide - 64.)))
            .p_4()
            .gap_4()
            .text_sm()
            .rounded(cx.theme().radius * 2.)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .shadow_lg()
            .on_hover(cx.listener(|this, over: &bool, _, cx| this.point_at_menu(*over, cx)))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if this.over_button != Some(Menu::Limits) {
                    this.close_menu();
                    cx.notify();
                }
            }))
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(to_user::LIMITS),
                    )
                    .child(div().text_xs().text_color(muted).child(to_user::RESETS_IN)),
            )
            .children(agents)
            .with_animation(
                "limits-arrive",
                Animation::new(ARRIVE).with_easing(ease_out_quint()),
                |this, delta| this.opacity(delta).mb(px(delta * 6.)),
            );
        let place = anchored()
            .anchor(Anchor::BottomRight)
            .snap_to_window_with_margin(px(12.))
            .child(menu);
        div().absolute().top_0().right_0().child(deferred(place))
    }

    fn limits_of(&self, provider: Provider, cx: &App) -> Div {
        let muted = cx.theme().muted_foreground;
        let now = now_millis() / 1000;
        let note = |text: String| div().pl_4().text_color(muted).child(text);
        let rows = match self.limits.get(&provider) {
            None => vec![note(to_user::ASKING_LIMITS.into())],
            Some(Err(error)) => vec![note(error.clone())],
            Some(Ok(limits)) => {
                let own = format!("{}, ", provider.name());
                let rows = limits.iter().map(|limit| {
                    let left = limit.resets.map(|at| at.saturating_sub(now));
                    let used = if left == Some(0) { 0 } else { limit.used };
                    let part = relative(left_of(used) as f32 / 100.);
                    let color = self.limit_color(provider, used, cx);
                    let name = limit.name.strip_prefix(&own).unwrap_or(&limit.name);
                    let left = left.filter(|left| *left > 0).map(to_user::time_left);
                    h_flex()
                        .pl_4()
                        .gap_3()
                        .child(
                            div()
                                .w(px(132.))
                                .flex_shrink_0()
                                .truncate()
                                .child(to_user::capital(name)),
                        )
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
                                .w(px(38.))
                                .flex_shrink_0()
                                .text_right()
                                .child(format!("%{}", left_of(used))),
                        )
                        .child(
                            div()
                                .w(px(72.))
                                .flex_shrink_0()
                                .text_right()
                                .text_xs()
                                .text_color(muted)
                                .children(left),
                        )
                });
                rows.collect()
            }
        };
        v_flex()
            .gap_1p5()
            .child(
                h_flex()
                    .gap_2()
                    .child(dot(provider_color(provider)))
                    .child(provider.name()),
            )
            .children(rows)
    }
}

pub(super) fn left_of(used: u32) -> u32 {
    100 - used.min(100)
}

/// One arc for each agent, filled as far as its limit is left.
fn ring(arcs: Vec<Arc>, track: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let center = bounds.center();
            let radius = (SIZE - STROKE) / 2.;
            let gap = if arcs.len() > 1 { GAP } else { 0. };
            let share = std::f32::consts::TAU / arcs.len().max(1) as f32;
            let mut draw = |from: f32, length: f32, color: Hsla| {
                let at = |angle: f32| {
                    center + point(px(angle.sin() * radius), px(-angle.cos() * radius))
                };
                let parts = (length * 10.).ceil().max(1.) as usize;
                let mut path = PathBuilder::stroke(px(STROKE));
                path.move_to(at(from));
                for part in 1..=parts {
                    path.line_to(at(from + length * part as f32 / parts as f32));
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            };
            for (ix, arc) in arcs.iter().enumerate() {
                let (from, length) = (share * ix as f32 + gap / 2., share - gap);
                draw(from, length, track);
                if arc.left > 0. {
                    draw(from, length * arc.left.max(0.08), arc.color);
                }
            }
        },
    )
    .size_full()
}
