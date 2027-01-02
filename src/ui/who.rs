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
const ROW: f32 = 36.;
/// The same for both pages: the mouse must not end up outside on the way back.
const HEIGHT: f32 = 326.;
const EFFORTS: f32 = 64.;

impl Workspace {
    fn short_model(&self, provider: Provider) -> String {
        let id = self.settings.model(provider);
        match self.has_agent(provider) {
            false => to_user::NOT_INSTALLED.into(),
            true if id.is_empty() => to_user::NO_MODEL.into(),
            true => {
                let name = self.model_name(provider, &id);
                to_user::with_effort(&name, &self.engine(provider).effort)
            }
        }
    }

    pub(super) fn model_name(&self, provider: Provider, id: &str) -> String {
        let known = self.known_model(provider, id);
        let name = known.map_or_else(|| models::label(id), |m| m.name.clone());
        let short = name.strip_prefix(provider.name()).map(str::trim_start);
        short.map_or(name.clone(), String::from)
    }

    pub(super) fn agents_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let targets = &self.settings.targets;
        let way = self.settings.way();
        let muted = cx.theme().muted_foreground;
        let open = self.menu() == Some(Menu::Agents);
        let model = (way == Way::Alone).then(|| targets.first().map(|p| self.short_model(*p)));
        let full = targets.iter().filter_map(|p| self.highest_limit(*p)).max();
        let button = Button::new("agents")
            .ghost()
            .small()
            .selected(open)
            .child(
                h_flex()
                    .min_w_0()
                    .gap_1p5()
                    .children(targets.iter().map(|p| dot(provider_color(*p))))
                    .child(
                        div()
                            .flex_shrink_0()
                            .child(to_user::who_answers(targets, way)),
                    )
                    .children(model.flatten().map(|model| {
                        let model = div().min_w_0().max_w(px(190.)).truncate().child(model);
                        model.text_color(muted)
                    }))
                    .children(full.map(|used| {
                        let used = div().flex_shrink_0().child(format!("%{used}"));
                        used.text_color(cx.theme().danger)
                    }))
                    .child(Icon::new(IconName::ChevronDown).xsmall()),
            )
            .on_click(cx.listener(|this, _, _, cx| this.open_menu(Menu::Agents, cx)));
        div()
            .id("agents-place")
            .debug_selector(|| "agents".into())
            .flex_shrink_0()
            .on_hover(
                cx.listener(|this, over: &bool, _, cx| {
                    this.point_at_button(Menu::Agents, *over, cx)
                }),
            )
            .child(button)
    }

    pub(super) fn agents_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let inside = match self.choosing {
            Some(provider) => self.model_list(provider, cx).into_any_element(),
            None => self.who_list(cx).into_any_element(),
        };
        let menu = div()
            .id("agents-menu")
            .occlude()
            .absolute()
            .right_0()
            .w(px(330.))
            .h(px(HEIGHT))
            .p_1p5()
            .text_sm()
            .rounded(cx.theme().radius * 1.5)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .shadow_lg()
            .on_hover(cx.listener(|this, over: &bool, _, cx| this.point_at_menu(*over, cx)))
            .child(inside)
            .with_animation(
                "agents-arrive",
                Animation::new(ARRIVE).with_easing(ease_out_quint()),
                |this, delta| this.opacity(delta).bottom(px(24. + delta * 6.)),
            );
        deferred(menu)
    }

    fn who_list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let writer = self.settings.targets.first().copied();
        let agents = Provider::ALL.map(|provider| self.agent_row(provider, cx));
        let others = Provider::ALL.into_iter().filter(|p| Some(*p) != writer);
        let others: Vec<_> = others.map(|p| self.second_agent(p, cx)).collect();
        let limits = Button::new("limits")
            .ghost()
            .xsmall()
            .label(to_user::LIMITS)
            .tooltip(to_user::LIMITS_KEY)
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_menu();
                this.toggle_limits(cx)
            }));
        let title = |text: &'static str| div().px_2().text_xs().text_color(muted).child(text);
        v_flex()
            .size_full()
            .child(
                h_flex()
                    .h(px(26.))
                    .justify_between()
                    .child(title(to_user::WHO_ANSWERS))
                    .child(limits),
            )
            .children(agents)
            .children(writer.map(|writer| self.efforts(writer, cx)))
            .child(div().my_2().h_px().bg(cx.theme().border))
            .child(title(to_user::SECOND_AGENT))
            .child(h_flex().px_1().pt_1p5().gap_1().children(others))
            .child(div().px_1().pt_1p5().child(self.ways(cx)))
    }

    fn agent_row(&self, provider: Provider, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let color = provider_color(provider);
        let muted = cx.theme().muted_foreground;
        let on = self.settings.targets.first() == Some(&provider);
        let model = h_flex()
            .id("model")
            .role(Role::Button)
            .aria_label(to_user::models_of(provider))
            .flex_shrink_0()
            .px_2()
            .h_full()
            .gap_1()
            .rounded(cx.theme().radius)
            .text_xs()
            .text_color(muted)
            .hover(|this| {
                this.bg(cx.theme().foreground.opacity(0.1))
                    .text_color(cx.theme().foreground)
            })
            .child(
                div()
                    .max_w(px(180.))
                    .truncate()
                    .child(self.short_model(provider)),
            )
            .child(Icon::new(IconName::ChevronRight).xsmall())
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.choosing = Some(provider);
                cx.notify();
            }));
        h_flex()
            .id(provider.name())
            .debug_selector(move || format!("agent-{}", provider.name()))
            .role(Role::Button)
            .aria_label(provider.name())
            .flex_shrink_0()
            .h(px(ROW))
            .pl_2()
            .pr_1()
            .gap_2()
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .hover(|this| this.bg(cx.theme().foreground.opacity(0.06)))
            .child(dot(color))
            .child(provider.name())
            .when(on, |this| {
                this.child(Icon::new(IconName::Check).small().text_color(color))
            })
            .children(self.highest_limit(provider).map(|used| {
                let used = div().text_xs().child(format!("%{used}"));
                used.text_color(cx.theme().danger)
            }))
            .child(div().flex_1())
            .child(model)
            .on_click(cx.listener(move |this, _, _, cx| this.set_worker(provider, cx)))
    }

    fn second_agent(&self, provider: Provider, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let color = provider_color(provider);
        let on = self.settings.targets.iter().skip(1).any(|p| *p == provider);
        h_flex()
            .id(SharedString::from(format!("second-{}", provider.name())))
            .role(Role::Button)
            .aria_label(provider.name())
            .flex_1()
            .h(px(28.))
            .justify_center()
            .gap_1p5()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .cursor_pointer()
            .map(|this| match on {
                true => this.border_color(color).bg(color.opacity(0.16)),
                false => this
                    .text_color(cx.theme().muted_foreground)
                    .hover(|this| this.bg(cx.theme().foreground.opacity(0.06))),
            })
            .child(match on {
                true => Icon::new(IconName::Check).xsmall().text_color(color),
                false => Icon::new(IconName::Plus).xsmall(),
            })
            .child(provider.name())
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_second(provider, cx)))
    }

    fn model_list(&self, provider: Provider, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let chosen = self.settings.model(provider);
        let note = match self.models.get(&provider) {
            _ if !self.has_agent(provider) => Some(to_user::not_on_this_mac(provider.name())),
            None => Some(to_user::ASKING_MODELS.into()),
            Some(Err(error)) => Some(error.clone()),
            Some(Ok(_)) => None,
        };
        let models = self.models.get(&provider).and_then(|m| m.as_ref().ok());
        let rows = models.into_iter().flatten().map(|model| {
            let id = model.id.clone();
            let on = model.is(&chosen);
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
            .when(on, |this| {
                let color = provider_color(provider);
                this.child(Icon::new(IconName::Check).small().text_color(color))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.choose_model(provider, id.clone(), cx)
            }))
        });
        let rows: Vec<_> = rows.collect();
        v_flex()
            .size_full()
            .gap_1()
            .child(
                view::menu_row("back", to_user::BACK, cx)
                    .child(Icon::new(IconName::ChevronLeft).small())
                    .child(to_user::models_of(provider))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.choosing = None;
                        cx.notify();
                    })),
            )
            .children(note.map(|note| div().px_2().py_1().text_color(muted).child(note)))
            .child(
                v_flex()
                    .id(SharedString::from(format!("models-{}", provider.name())))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows),
            )
            .child(div().h_px().bg(cx.theme().border))
            .child(self.efforts(provider, cx))
    }

    fn efforts(&self, provider: Provider, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let model = self.known_model(provider, &self.settings.model(provider));
        let efforts = model.map(|model| model.efforts.clone());
        let muted = cx.theme().muted_foreground;
        let now = self.engine(provider).effort;
        let levels = efforts.iter().flatten().map(|effort| {
            let (level, on) = (effort.level.clone(), effort.level == now);
            let label = to_user::effort(&level);
            div()
                .id(SharedString::from(format!("effort-{level}")))
                .debug_selector({
                    let level = level.clone();
                    move || format!("effort-{level}")
                })
                .role(Role::Button)
                .aria_label(label.clone())
                .flex_auto()
                .text_center()
                .py_1()
                .rounded(cx.theme().radius)
                .text_xs()
                .cursor_pointer()
                .map(|this| match on {
                    true => this.bg(provider_color(provider).opacity(0.3)),
                    false => this
                        .text_color(muted)
                        .hover(|this| this.text_color(cx.theme().foreground)),
                })
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.choose_effort(provider, level.clone(), cx)
                }))
        });
        let levels: Vec<_> = levels.collect();
        let title = match efforts.is_some() && levels.is_empty() {
            true => to_user::NO_EFFORT,
            false => to_user::EFFORT,
        };
        v_flex()
            .flex_shrink_0()
            .h(px(EFFORTS))
            .pt_2()
            .gap_1p5()
            .child(div().px_2().text_xs().text_color(muted).child(title))
            .when(!levels.is_empty(), |this| {
                this.child(
                    h_flex()
                        .p_0p5()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().secondary)
                        .children(levels),
                )
            })
    }

    /// Visible even without a second agent, so that nothing moves when one is added.
    fn ways(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let now = self.settings.way();
        let ways = [Way::Checked, Way::Apart].map(|way| {
            let label = to_user::way(way);
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(label)
                .flex_1()
                .text_center()
                .py_0p5()
                .rounded(cx.theme().radius)
                .text_xs()
                .map(|this| match way == now {
                    true => this.bg(cx.theme().background),
                    false => this.text_color(muted),
                })
                .child(label)
                .when(now != Way::Alone, |this| {
                    this.cursor_pointer()
                        .hover(|this| this.text_color(cx.theme().foreground))
                        .on_click(cx.listener(move |this, _, _, cx| this.choose_way(way, cx)))
                })
        });
        h_flex()
            .p_0p5()
            .rounded(cx.theme().radius)
            .bg(cx.theme().secondary)
            .when(now == Way::Alone, |this| this.opacity(0.4))
            .children(ways)
    }
}
