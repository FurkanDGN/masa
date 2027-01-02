use super::{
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
const SLIDE: Duration = Duration::from_millis(160);
const WIDTH: f32 = 272.;
const PAD: f32 = 12.;
const TRACK: f32 = WIDTH - 2. * PAD - 2.;
const KNOB: f32 = 26.;
const BAR: f32 = 22.;
const DOT: f32 = 4.;
const REACH: f32 = 44.;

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
        let targets = &self.settings.targets;
        let chosen = self.engine_of.filter(|p| targets.contains(p));
        chosen.or(targets.first().copied())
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
        (self.engine_page, self.slid_from) = (page, None);
        cx.notify();
    }

    fn slide_to(&mut self, provider: Provider, level: String, cx: &mut Context<Self>) {
        let now = self.engine(provider).effort;
        if now == level {
            return;
        }
        let model = self.known_model(provider, &self.settings.model(provider));
        self.slid_from = model.and_then(|model| {
            let at = model.efforts.iter().position(|e| e.level == now)?;
            Some(place(at, model.efforts.len()))
        });
        self.set_effort(provider, level, cx);
    }

    pub(super) fn engine_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let open = self.menu() == Some(Menu::Engine);
        let writer = self.settings.targets.first().copied();
        let engine = writer.map(|writer| self.engine(writer)).unwrap_or_default();
        let model = writer.map(|writer| self.short_model(writer));
        let button = Button::new("engine")
            .ghost()
            .small()
            .rounded(px(999.))
            .selected(open)
            .child(
                h_flex()
                    .gap_1()
                    .when(engine.fast.is_some(), |this| this.child(bolt().xsmall()))
                    .children(model.map(|model| div().max_w(px(150.)).truncate().child(model)))
                    .child(
                        div()
                            .text_color(muted)
                            .child(to_user::effort(&engine.effort)),
                    ),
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
                EnginePage::OldModels => self.models_page(provider, true, cx).into_any_element(),
            };
            v_flex()
                .children(self.engine_tabs(provider, cx))
                .child(page)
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

    fn engine_tabs(
        &self,
        now: Provider,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let targets = self.settings.targets.clone();
        let tabs = (targets.len() > 1).then(|| {
            targets.into_iter().map(|provider| {
                h_flex()
                    .id(provider.name())
                    .debug_selector(move || format!("engine-{}", provider.name()))
                    .role(Role::Tab)
                    .aria_label(provider.name())
                    .flex_1()
                    .justify_center()
                    .gap_1p5()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .cursor_pointer()
                    .when(provider == now, |this| this.bg(cx.theme().secondary))
                    .hover(|this| this.bg(cx.theme().foreground.opacity(0.08)))
                    .child(dot(provider_color(provider)))
                    .child(provider.name())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.engine_of = Some(provider);
                        this.open_engine_page(EnginePage::Effort, cx);
                    }))
            })
        })?;
        let tabs: Vec<_> = tabs.collect();
        Some(h_flex().px_1p5().pt_1p5().gap_1().children(tabs))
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
        let from = self.slid_from.unwrap_or(to);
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
        let moved = SharedString::from(format!("slide-{}-{now}", provider.name()));
        let slide = || Animation::new(SLIDE).with_easing(ease_out_quint());
        let between = move |delta: f32| from + (to - from) * delta;
        let fill = div()
            .absolute()
            .left_0()
            .top(px(top))
            .h(px(BAR))
            .rounded_full()
            .bg(color)
            .with_animation((moved.clone(), 0usize), slide(), move |this, delta| {
                this.w(px(between(delta) + KNOB / 2.))
            });
        let knob = div()
            .absolute()
            .top(px((REACH - KNOB) / 2.))
            .size(px(KNOB))
            .rounded_full()
            .bg(gpui_kit::white())
            .shadow_md()
            .with_animation((moved, 1usize), slide(), move |this, delta| {
                this.left(px(between(delta) - KNOB / 2.))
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
        let muted = cx.theme().muted_foreground;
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
        v_flex()
            .p_1p5()
            .child(
                view::menu_row("back", to_user::BACK, cx)
                    .text_color(muted)
                    .child(Icon::new(IconName::ChevronLeft).small())
                    .child(title)
                    .on_click(cx.listener(move |this, _, _, cx| this.open_engine_page(back, cx))),
            )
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
            })
    }
}
