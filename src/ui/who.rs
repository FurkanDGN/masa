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
const HEIGHT: f32 = 252.;

impl Workspace {
    /// Short while an agent works, so that the buttons of that time fit in the row.
    pub(super) fn agents_button(
        &self,
        short: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let targets = &self.settings.targets;
        let way = self.settings.way();
        let open = self.menu() == Some(Menu::Agents);
        let full = targets.iter().filter_map(|p| self.highest_limit(*p)).max();
        let button =
            Button::new("agents")
                .ghost()
                .small()
                .selected(open)
                .child(
                    h_flex()
                        .min_w_0()
                        .gap_1p5()
                        .children(targets.iter().map(|p| dot(provider_color(*p))))
                        .child(div().flex_shrink_0().child(
                            match targets.first().filter(|_| short) {
                                Some(writer) => writer.name().to_string(),
                                None => to_user::who_answers(targets, way).to_string(),
                            },
                        ))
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
            .child(self.who_list(cx))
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
            .child(div().my_2().h_px().bg(cx.theme().border))
            .child(title(to_user::SECOND_AGENT))
            .child(h_flex().px_1().pt_1p5().gap_1().children(others))
            .child(div().px_1().pt_1p5().child(self.ways(cx)))
    }

    fn agent_row(&self, provider: Provider, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let color = provider_color(provider);
        let on = self.settings.targets.first() == Some(&provider);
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
