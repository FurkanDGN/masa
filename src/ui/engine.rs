use super::{
    glide::glide,
    view::{dot, provider_color},
    *,
};
use crate::texts::to_user;
use gpui_kit::{
    component::{
        ActiveTheme as _, Icon, IconName, Selectable as _, Sizable as _, button::Button,
        button::ButtonVariants as _, h_flex, v_flex,
    },
    prelude::FluentBuilder as _,
};

const ARRIVE: Duration = Duration::from_millis(180);
const SLIDE: Duration = Duration::from_millis(260);
const TURN: f32 = 28.;
const TAB: f32 = (WIDTH - 2. - 12.) / 3.;
const TAB_HIGH: f32 = 30.;
const WIDTH: f32 = 272.;
const PAD: f32 = 12.;
const TRACK: f32 = WIDTH - 2. * PAD - 2.;
const KNOB: f32 = 26.;
const BAR: f32 = 22.;
const DOT: f32 = 4.;
const REACH: f32 = 44.;
/// Together as wide as the track.
const WAYS: [(Way, f32); 3] = [(Way::Alone, 48.), (Way::Checked, 90.), (Way::Apart, 108.)];

/// The middle of the knob, from the left end of the track.
fn place(step: usize, steps: usize) -> f32 {
    let part = match steps {
        0 | 1 => 1.,
        _ => step as f32 / (steps - 1) as f32,
    };
    KNOB / 2. + part * (TRACK - KNOB)
}

fn bolt() -> Icon {
    Icon::empty().data(include_bytes!("../../assets/hizli.svg"))
}

impl Workspace {
    fn engine_provider(&self) -> Option<Provider> {
        self.other_agent()
            .or(self.settings.targets.first().copied())
    }

    /// The second agent whose engine is being chosen.
    fn other_agent(&self) -> Option<Provider> {
        let mut others = self.settings.targets.iter().skip(1).copied();
        others.find(|p| self.engine_of == Some(*p))
    }

    fn others_do(&self) -> Option<String> {
        to_user::others_do(&self.settings.targets, self.settings.way())
    }

    fn short_model(&self, provider: Provider) -> String {
        let id = self.settings.model(provider);
        match self.has_agent(provider) {
            false => to_user::NOT_INSTALLED.into(),
            true if id.is_empty() => to_user::NO_MODEL.into(),
            true => self.model_name(provider, &id),
        }
    }

    pub(super) fn model_name(&self, provider: Provider, id: &str) -> String {
        let known = self.known_model(provider, id);
        let name = known.map_or_else(|| models::label(id), |m| m.name.clone());
        let short = name.strip_prefix(provider.name()).map(str::trim_start);
        let short = short.or(name.strip_prefix("GPT-"));
        short.map_or(name.clone(), String::from)
    }

    pub fn open_engine_page(&mut self, page: EnginePage, cx: &mut Context<Self>) {
        let depth = |page, other: bool| match page {
            EnginePage::Effort if other => 2,
            EnginePage::Effort => 0,
            EnginePage::Others => 1,
            EnginePage::Models => 3,
            EnginePage::OldModels => 4,
        };
        let other = self.other_agent().is_some();
        let (from, to) = (depth(self.engine_page, other), depth(page, other));
        self.engine_turn = if to < from { -TURN } else { TURN };
        self.engine_page = page;
        cx.notify();
    }

    fn slide_to(&mut self, provider: Provider, level: String, cx: &mut Context<Self>) {
        if self.engine(provider).effort != level {
            self.set_effort(provider, level, cx);
        }
    }

    /// Short while an agent works, so that the buttons of that time fit in the row.
    pub(super) fn engine_button(
        &self,
        short: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let open = self.menu() == Some(Menu::Engine);
        let targets = &self.settings.targets;
        let writer = targets.first().copied();
        let engine = writer.map(|writer| self.engine(writer)).unwrap_or_default();
        let name = writer.map_or(to_user::PICK_WHO, |writer| writer.name());
        let model = writer.map(|writer| self.short_model(writer));
        let others = self.others_do().filter(|_| !short);
        let full = targets.iter().filter_map(|p| self.highest_limit(*p)).max();
        let button = Button::new("engine")
            .ghost()
            .small()
            .rounded(px(999.))
            .selected(open)
            .child(
                h_flex()
                    .gap_1()
                    .children(targets.iter().map(|p| dot(provider_color(*p))))
                    .child(div().pl_0p5().child(name))
                    .when(engine.fast.is_some(), |this| this.child(bolt().xsmall()))
                    .children(model.map(|model| div().max_w(px(150.)).truncate().child(model)))
                    .child(
                        div()
                            .text_color(muted)
                            .child(to_user::effort(&engine.effort)),
                    )
                    .children(others.map(|others| {
                        let others = div().child(format!("· {others}"));
                        others.text_color(muted)
                    }))
                    .children(full.map(|used| {
                        let used = div().child(format!("%{used}"));
                        used.text_color(cx.theme().danger)
                    }))
                    .child(Icon::new(IconName::ChevronDown).xsmall()),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                match this.menu == Some(Menu::Engine) && this.menu_held {
                    true => this.close_menu(),
                    false => {
                        if this.menu != Some(Menu::Engine) {
                            this.open_menu(Menu::Engine, cx);
                        }
                        this.menu_held = true;
                    }
                }
                cx.notify();
            }));
        div()
            .id("engine-place")
            .debug_selector(|| "engine".into())
            .relative()
            .flex_shrink_0()
            .on_hover(
                cx.listener(|this, over: &bool, _, cx| {
                    this.point_at_button(Menu::Engine, *over, cx)
                }),
            )
            .child(button)
            .when(open, |this| this.child(self.engine_menu(cx)))
    }

    fn engine_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let inside = self.engine_provider().map(|provider| {
            let page = match self.engine_page {
                EnginePage::Effort => self.effort_page(provider, cx).into_any_element(),
                EnginePage::Models => self.models_page(provider, false, cx).into_any_element(),
                EnginePage::Others => self.others_page(cx).into_any_element(),
                EnginePage::OldModels => self.models_page(provider, true, cx).into_any_element(),
            };
            let effort = self.engine_page == EnginePage::Effort;
            let writers = effort && self.other_agent().is_none();
            let back = self.other_agent().filter(|_| effort);
            let page = v_flex()
                .children(back.map(|other| self.back_row(other.name(), EnginePage::Others, cx)))
                .when(writers, |this| this.child(self.engine_tabs(cx)))
                .child(page)
                .when(writers, |this| this.child(self.more_rows(cx)));
            self.turning_page(page)
        });
        let menu = div()
            .id("engine-menu")
            .occlude()
            .absolute()
            .right_0()
            .w(px(WIDTH))
            .text_sm()
            .rounded(cx.theme().radius * 2.)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .shadow_lg()
            .on_hover(cx.listener(|this, over: &bool, _, cx| this.point_at_menu(*over, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.menu_held = true),
            )
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if this.over_button != Some(Menu::Engine) {
                    this.close_menu();
                    cx.notify();
                }
            }))
            .children(inside)
            .with_animation(
                "engine-arrive",
                Animation::new(ARRIVE).with_easing(ease_out_quint()),
                |this, delta| this.opacity(delta).bottom(px(24. + delta * 6.)),
            );
        deferred(menu)
    }

    /// The menu grows and shrinks with its page, and the page comes from the side it is on.
    fn turning_page(&self, page: Div) -> impl IntoElement + use<> {
        let turn = self.engine_turn;
        let name = SharedString::from(format!("page-{:?}-{:?}", self.engine_page, self.engine_of));
        let slide = Animation::new(SLIDE).with_easing(ease_out_quint());
        let page = page
            .relative()
            .with_animation(name, slide, move |this, delta| {
                if turn == 0. {
                    return this;
                }
                this.left(px(turn * (1. - delta))).opacity(delta)
            });
        let seen = self.engine_height.clone();
        let high = seen.get();
        let measure = canvas(
            move |bounds, window, _| {
                let high = f32::from(bounds.size.height);
                if (seen.replace(high) - high).abs() > 0.5 {
                    window.on_next_frame(|window, _| window.refresh());
                }
            },
            |_, _, _, _| {},
        );
        let page = div()
            .relative()
            .w_full()
            .flex_shrink_0()
            .child(measure.absolute().size_full())
            .child(page);
        let page = Cell::new(Some(page));
        let key = if high == 0. {
            "unmeasured"
        } else {
            "page-height"
        };
        glide(key, high, SLIDE, move |now| {
            v_flex()
                .overflow_hidden()
                .when(now > 0., |this| this.h(px(now)))
                .children(page.take())
        })
    }

    fn engine_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let now = self.settings.targets.first();
        let at = Provider::ALL.iter().position(|p| Some(p) == now);
        let tabs = Provider::ALL.map(|provider| {
            h_flex()
                .id(provider.name())
                .debug_selector(move || format!("agent-{}", provider.name()))
                .role(Role::Tab)
                .aria_label(provider.name())
                .w(px(TAB))
                .h_full()
                .justify_center()
                .gap_1p5()
                .rounded(cx.theme().radius)
                .cursor_pointer()
                .hover(|this| this.bg(cx.theme().foreground.opacity(0.05)))
                .child(dot(provider_color(provider)))
                .child(provider.name())
                .on_click(cx.listener(move |this, _, _, cx| this.set_worker(provider, cx)))
        });
        let (radius, color) = (cx.theme().radius, cx.theme().secondary);
        let thumb = at.map(|at| {
            glide("agent-thumb", at as f32 * TAB, SLIDE, move |left| {
                let thumb = div().absolute().left(px(left)).w(px(TAB)).h_full();
                thumb.rounded(radius).bg(color)
            })
        });
        h_flex()
            .relative()
            .mx_1p5()
            .mt_1p5()
            .h(px(TAB_HIGH))
            .children(thumb)
            .children(tabs)
    }

    fn back_row(
        &self,
        title: &'static str,
        to: EnginePage,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let row = view::menu_row("back", to_user::BACK, cx)
            .text_color(cx.theme().muted_foreground)
            .child(Icon::new(IconName::ChevronLeft).small())
            .child(title)
            .on_click(cx.listener(move |this, _, _, cx| {
                if to == EnginePage::Others {
                    this.engine_of = None;
                }
                this.open_engine_page(to, cx)
            }));
        div().px_1p5().pt_1p5().child(row)
    }

    fn more_rows(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let others = self.others_do().unwrap_or(to_user::NO_ONE.into());
        let full = self.settings.targets.iter();
        let full = full.filter_map(|p| self.highest_limit(*p)).max();
        let row = |id: &'static str, title: &'static str, cx: &App| {
            view::menu_row(id, title, cx).child(div().flex_1().child(title))
        };
        let second = row("second", to_user::SECOND_AGENT, cx)
            .debug_selector(|| "second".into())
            .child(div().text_color(muted).child(others))
            .child(Icon::new(IconName::ChevronRight).xsmall())
            .on_click(cx.listener(|this, _, _, cx| this.open_engine_page(EnginePage::Others, cx)));
        let limits = row("limits", to_user::LIMITS, cx)
            .children(full.map(|used| {
                let used = div().child(format!("%{used}"));
                used.text_color(cx.theme().danger)
            }))
            .child(Icon::new(IconName::ChevronRight).xsmall())
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_menu();
                this.toggle_limits(cx)
            }));
        v_flex()
            .p_1p5()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(second)
            .child(limits)
    }

    fn others_page(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let targets = &self.settings.targets;
        let writer = targets.first().copied();
        let what = to_user::what_happens(targets, self.settings.way());
        let others = Provider::ALL.into_iter().filter(|p| Some(*p) != writer);
        let others: Vec<_> = others.map(|p| self.other_card(p, cx)).collect();
        v_flex()
            .child(self.back_row(to_user::SECOND_AGENT, EnginePage::Effort, cx))
            .child(
                v_flex()
                    .p(px(PAD))
                    .pt_2()
                    .gap_3()
                    .child(h_flex().gap_2().children(others))
                    .child(self.ways(cx))
                    .child(
                        div()
                            .text_xs()
                            .text_center()
                            .text_color(cx.theme().muted_foreground)
                            .child(what),
                    ),
            )
    }

    fn other_card(&self, provider: Provider, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let color = provider_color(provider);
        let on = self.settings.targets.contains(&provider);
        let level = self.engine(provider).effort;
        let model = h_flex()
            .id("engine")
            .role(Role::Button)
            .aria_label(to_user::NO_MODEL)
            .min_w_0()
            .max_w_full()
            .gap_0p5()
            .text_xs()
            .text_color(muted)
            .hover(|this| this.text_color(cx.theme().foreground))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(to_user::with_effort(&self.short_model(provider), &level)),
            )
            .child(Icon::new(IconName::ChevronRight).xsmall())
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if !this.settings.targets.contains(&provider) {
                    this.toggle_second(provider, cx);
                }
                this.engine_of = Some(provider);
                this.open_engine_page(EnginePage::Effort, cx);
            }));
        let name = format!("second-{}", provider.name());
        let radius = cx.theme().radius * 1.5;
        let border = cx.theme().border;
        let lit = glide(format!("lit-{name}"), f32::from(on), SLIDE, move |lit| {
            let glow = div().absolute().inset_0().rounded(radius);
            div()
                .absolute()
                .inset_0()
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(radius)
                        .border_1()
                        .border_color(border),
                )
                .child(
                    glow.border_1()
                        .border_color(color)
                        .bg(color.opacity(0.16))
                        .opacity(lit),
                )
        });
        let mark = glide(format!("mark-{name}"), f32::from(on), SLIDE, move |lit| {
            let side = 16.;
            let check = div().absolute().inset_0().rounded_full().bg(color);
            div()
                .relative()
                .flex_shrink_0()
                .size(px(side))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded_full()
                        .border_1()
                        .border_color(muted.opacity(0.6 * (1. - lit))),
                )
                .child(
                    check
                        .flex()
                        .items_center()
                        .justify_center()
                        .opacity(lit)
                        .child(
                            Icon::new(IconName::Check)
                                .size(px(4. + 7. * lit))
                                .text_color(gpui_kit::white()),
                        ),
                )
        });
        v_flex()
            .id(SharedString::from(name.clone()))
            .debug_selector(move || name)
            .role(Role::Button)
            .aria_label(provider.name())
            .relative()
            .flex_1()
            .min_w_0()
            .px(px(10.))
            .py_2()
            .gap_1()
            .rounded(radius)
            .cursor_pointer()
            .hover(|this| this.bg(cx.theme().foreground.opacity(0.05)))
            .child(lit)
            .child(
                h_flex()
                    .gap_1p5()
                    .child(dot(color))
                    .child(div().flex_1().child(provider.name()))
                    .child(mark),
            )
            .child(model)
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_second(provider, cx)))
    }

    fn ways(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let now = self.settings.way();
        let mut left = 0.;
        let mut place = (0., 0.);
        let ways = WAYS.map(|(way, wide)| {
            if way == now {
                place = (left, wide);
            }
            left += wide;
            let label = to_user::way(way);
            h_flex()
                .id(label)
                .debug_selector(move || format!("way-{way:?}"))
                .role(Role::Button)
                .aria_label(label)
                .w(px(wide))
                .h_full()
                .justify_center()
                .text_xs()
                .cursor_pointer()
                .when(way != now, |this| {
                    this.text_color(cx.theme().foreground.opacity(0.7))
                        .hover(|this| this.text_color(cx.theme().foreground))
                })
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.choose_way(way, cx)))
        });
        let (left, wide) = place;
        let color = cx.theme().foreground.opacity(0.16);
        let thumb = glide("way-left", left, SLIDE, move |left| {
            glide("way-wide", wide, SLIDE, move |wide| {
                let thumb = div().absolute().top(px(2.)).bottom(px(2.));
                thumb
                    .left(px(left + 2.))
                    .w(px(wide - 4.))
                    .rounded_full()
                    .bg(color)
            })
        });
        h_flex()
            .relative()
            .w(px(TRACK))
            .h(px(28.))
            .rounded_full()
            .bg(cx.theme().secondary)
            .child(thumb)
            .children(ways)
    }

    fn effort_page(&self, provider: Provider, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let engine = self.engine(provider);
        let known = self.known_model(provider, &engine.model);
        let own = known.and_then(|model| model.effort(""));
        let own = own.map(|effort| effort.level.clone());
        let at_own = own.as_ref() == Some(&engine.effort);
        let has_fast = known.is_some_and(|model| model.fast.is_some());
        let title = match (self.models.get(&provider), known) {
            _ if !self.has_agent(provider) => to_user::not_on_this_mac(provider.name()),
            (None, _) => to_user::ASKING_MODELS.into(),
            (Some(Err(error)), _) => error.clone(),
            (_, Some(model)) if model.efforts.is_empty() => to_user::NO_EFFORT.into(),
            _ => to_user::effort(&engine.effort),
        };
        let slides = known.is_some_and(|model| !model.efforts.is_empty());
        let color = provider_color(provider);
        let fast = has_fast.then(|| {
            Button::new("fast")
                .ghost()
                .small()
                .icon(bolt().text_color(match self.settings.fast {
                    true => color,
                    false => muted,
                }))
                .tooltip(to_user::FAST)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.fast = !this.settings.fast;
                    this.save_settings(cx);
                    cx.notify();
                }))
        });
        let back = own.filter(|_| !at_own).map(|own| {
            Button::new("own-effort")
                .ghost()
                .small()
                .icon(
                    Icon::empty()
                        .data(include_bytes!("../../assets/geri-al.svg"))
                        .text_color(muted),
                )
                .tooltip(to_user::OWN_EFFORT)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.slide_to(provider, own.clone(), cx);
                }))
        });
        let corner = || div().flex_shrink_0().w(px(28.));
        v_flex()
            .p(px(PAD))
            .gap_1()
            .child(
                h_flex()
                    .min_h(px(28.))
                    .child(corner().children(fast))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_center()
                            .when(slides, |this| {
                                this.text_lg()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(color)
                            })
                            .child(title),
                    )
                    .child(corner().children(back)),
            )
            .child(
                h_flex().justify_center().child(
                    h_flex()
                        .id("model")
                        .debug_selector(|| "engine-model".into())
                        .role(Role::Button)
                        .aria_label(to_user::NO_MODEL)
                        .px_2()
                        .py_0p5()
                        .gap_0p5()
                        .rounded(cx.theme().radius)
                        .cursor_pointer()
                        .hover(|this| this.bg(cx.theme().foreground.opacity(0.08)))
                        .child(self.short_model(provider))
                        .child(Icon::new(IconName::ChevronRight).xsmall())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_engine_page(EnginePage::Models, cx)
                        })),
                ),
            )
            .children(
                known
                    .filter(|_| slides)
                    .map(|model| self.effort_slider(provider, model, &engine.effort, cx)),
            )
    }

    fn effort_slider(
        &self,
        provider: Provider,
        model: &Model,
        now: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let steps = model.efforts.len();
        let at = model.efforts.iter().position(|e| e.level == now);
        let to = place(at.unwrap_or(0), steps);
        let top = (REACH - BAR) / 2.;
        let dots = (0..steps).map(|step| {
            div()
                .absolute()
                .left(px(place(step, steps) - DOT / 2.))
                .top(px((REACH - DOT) / 2.))
                .size(px(DOT))
                .rounded_full()
                .bg(cx.theme().foreground.opacity(0.4))
        });
        let zones = model.efforts.iter().enumerate().map(|(step, effort)| {
            let half = (TRACK - KNOB) / steps.saturating_sub(1).max(1) as f32 / 2.;
            let middle = place(step, steps);
            let left = if step == 0 { 0. } else { middle - half };
            let right = if step + 1 == steps {
                TRACK
            } else {
                middle + half
            };
            let (pressed, dragged) = (effort.level.clone(), effort.level.clone());
            let name = format!("effort-{}", effort.level);
            div()
                .id(SharedString::from(name.clone()))
                .debug_selector(move || name)
                .role(Role::Button)
                .aria_label(to_user::effort(&effort.level))
                .absolute()
                .left(px(left))
                .w(px(right - left))
                .h_full()
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| this.slide_to(provider, pressed.clone(), cx)),
                )
                .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                    if event.pressed_button == Some(MouseButton::Left) {
                        this.slide_to(provider, dragged.clone(), cx)
                    }
                }))
        });
        let color = provider_color(provider);
        let fill = glide("effort-fill", to, SLIDE, move |at| {
            div()
                .absolute()
                .left_0()
                .top(px(top))
                .h(px(BAR))
                .w(px(at + KNOB / 2.))
                .rounded_full()
                .bg(color)
        });
        let knob = glide("effort-knob", to, SLIDE, |at| {
            div()
                .absolute()
                .left(px(at - KNOB / 2.))
                .top(px((REACH - KNOB) / 2.))
                .size(px(KNOB))
                .rounded_full()
                .bg(gpui_kit::white())
                .shadow_md()
        });
        div()
            .relative()
            .w(px(TRACK))
            .h(px(REACH))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(top))
                    .w(px(TRACK))
                    .h(px(BAR))
                    .rounded_full()
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary),
            )
            .child(fill)
            .children(dots)
            .child(knob)
            .children(zones)
    }

    fn models_page(
        &self,
        provider: Provider,
        old: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let chosen = self.settings.model(provider);
        let models = self.models.get(&provider).and_then(|m| m.as_ref().ok());
        let models = models.map(Vec::as_slice).unwrap_or_default();
        let has_old = models.iter().any(|model| model.old);
        let rows = models.iter().filter(|model| model.old == old).map(|model| {
            let id = model.id.clone();
            view::menu_row(
                SharedString::from(format!("model-{}-{id}", provider.name())),
                &model.name,
                cx,
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(model.name.clone()),
            )
            .when(model.is(&chosen), |this| {
                this.child(Icon::new(IconName::Check).small())
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_model(provider, id.clone(), cx);
                this.open_engine_page(EnginePage::Effort, cx);
            }))
        });
        let rows: Vec<_> = rows.collect();
        let (title, back) = match old {
            true => (to_user::OLD_MODELS, EnginePage::Models),
            false => (to_user::NO_MODEL, EnginePage::Effort),
        };
        let rows = v_flex()
            .p_1p5()
            .pt_0()
            .child(
                v_flex()
                    .id(SharedString::from(format!(
                        "models-{}-{old}",
                        provider.name()
                    )))
                    .max_h(px(266.))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .when(!old && has_old, |this| {
                this.child(div().my_1().mx_2().h_px().bg(cx.theme().border))
                    .child(
                        view::menu_row("old-models", to_user::OLD_MODELS, cx)
                            .child(div().flex_1().child(to_user::OLD_MODELS))
                            .child(Icon::new(IconName::ChevronRight).small())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_engine_page(EnginePage::OldModels, cx)
                            })),
                    )
            });
        v_flex().child(self.back_row(title, back, cx)).child(rows)
    }
}
