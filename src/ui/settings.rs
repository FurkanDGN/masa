use super::view::{dot, provider_color};
use crate::texts::to_user;
use crate::{
    agents::Agents,
    beyin,
    catalog::Catalog,
    login,
    model::{Provider, now_millis},
    models::Model,
    permits::{Permit, Permits},
    store::Settings,
};
use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, IconName, Side,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenuItem},
        switch::Switch,
        v_flex,
    },
    prelude::FluentBuilder as _,
    *,
};
use std::{collections::HashMap, path::PathBuf};

pub enum SettingsEvent {
    AskFirst(bool),
    /// Allowed for good, or no longer.
    Permit(Permit, bool),
    Model(Provider, String),
    Vault(Option<PathBuf>),
    InstallVault,
    /// Server name and address.
    SignIn(String, String),
    Close,
}

/// The models a program offers, or why they are not known.
pub type Offer = Result<Vec<Model>, String>;

struct Row {
    provider: Provider,
    /// Empty means the program picks by itself.
    model: String,
    models: Option<Offer>,
    found: bool,
}

/// A remote MCP server that uses a sign-in instead of a fixed key.
struct Link {
    name: String,
    url: String,
    signed_in: bool,
    waiting: bool,
    message: Option<SharedString>,
}

pub struct SettingsPage {
    links: Vec<Link>,
    rows: Vec<Row>,
    ask_first: bool,
    permits: Permits,
    vault: Option<PathBuf>,
    vault_message: Option<SharedString>,
    installed_vault: Option<PathBuf>,
    installing: bool,
}

impl EventEmitter<SettingsEvent> for SettingsPage {}

impl SettingsPage {
    pub fn new(
        settings: Settings,
        agents: &Agents,
        (installed_vault, installing): (Option<PathBuf>, bool),
        permits: Permits,
        models: &HashMap<Provider, Offer>,
    ) -> Self {
        let rows = Provider::ALL
            .into_iter()
            .map(|provider| Row {
                provider,
                model: settings.model(provider),
                models: models.get(&provider).cloned(),
                found: agents.has(provider),
            })
            .collect();
        let logins = login::all(&agents.root);
        let links = Catalog::load(&agents.root)
            .servers
            .into_iter()
            .filter(|(_, server)| server.headers.is_empty())
            .filter_map(|(name, server)| {
                Some(Link {
                    signed_in: logins.get(&name).is_some_and(|l| l.works()),
                    url: server.url?,
                    waiting: false,
                    message: None,
                    name,
                })
            })
            .collect();
        Self {
            links,
            rows,
            ask_first: settings.ask_first,
            permits,
            vault: settings.vault,
            vault_message: None,
            installed_vault,
            installing,
        }
    }

    fn pick_vault(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(to_user::PICK.into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update(cx, |this, cx| this.set_vault(path, cx)).ok();
        })
        .detach();
    }

    fn install_vault(&mut self, cx: &mut Context<Self>) {
        if let Some(vault) = self.installed_vault.clone() {
            self.set_vault(vault, cx);
            return;
        }
        self.installing = true;
        self.vault_message = None;
        cx.emit(SettingsEvent::InstallVault);
        cx.notify();
    }

    pub fn install_finished(&mut self, result: Result<PathBuf, String>, cx: &mut Context<Self>) {
        self.installing = false;
        match result {
            Ok(vault) => self.set_vault(vault, cx),
            Err(error) => self.vault_message = Some(error.into()),
        }
        cx.notify();
    }

    pub fn sign_in_finished(
        &mut self,
        name: &str,
        result: Result<(), String>,
        cx: &mut Context<Self>,
    ) {
        if let Some(link) = self.links.iter_mut().find(|l| l.name == name) {
            link.waiting = false;
            link.signed_in |= result.is_ok();
            link.message = result.err().map(Into::into);
        }
        cx.notify();
    }

    fn link(&self, ix: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let link = &self.links[ix];
        let (muted, danger) = (cx.theme().muted_foreground, cx.theme().danger);
        let state = match (link.waiting, link.signed_in) {
            (true, _) => to_user::APPROVE_IN_BROWSER,
            (_, true) => to_user::CONNECTED,
            (_, false) => to_user::SIGN_IN_NEEDED,
        };
        h_flex()
            .gap_3()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(link.name.clone())
                    .child(div().text_sm().text_color(muted).child(state))
                    .when_some(link.message.clone(), |this, message| {
                        this.child(div().text_sm().text_color(danger).child(message))
                    }),
            )
            .child(
                Button::new(("sign-in", ix))
                    .label(if link.signed_in {
                        to_user::SIGN_IN_AGAIN
                    } else {
                        to_user::SIGN_IN
                    })
                    .when(!link.signed_in, |this| this.primary())
                    .loading(link.waiting)
                    .disabled(link.waiting)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let link = &mut this.links[ix];
                        link.waiting = true;
                        link.message = None;
                        cx.emit(SettingsEvent::SignIn(link.name.clone(), link.url.clone()));
                        cx.notify();
                    })),
            )
    }

    pub fn set_models(&mut self, provider: Provider, models: Offer, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.provider == provider) {
            row.models = Some(models);
        }
        cx.notify();
    }

    fn choose(&mut self, provider: Provider, model: String, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.provider == provider) {
            row.model = model.clone();
        }
        cx.emit(SettingsEvent::Model(provider, model));
        cx.notify();
    }

    pub fn set_permits(&mut self, permits: Permits, cx: &mut Context<Self>) {
        self.permits = permits;
        cx.notify();
    }

    fn permit_row(
        &self,
        permit: &Permit,
        about: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let yes = about.is_some();
        let text = to_user::permit(permit);
        let label = match yes {
            true => to_user::ALWAYS_ALLOW,
            false => to_user::TAKE_BACK,
        };
        let permit = permit.clone();
        h_flex()
            .gap_3()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().line_clamp(4).child(text.clone()))
                    .children(about.map(|about| {
                        let about = div().text_sm().truncate().child(about);
                        about.text_color(cx.theme().muted_foreground)
                    })),
            )
            .child(
                Button::new(SharedString::from(format!("permit-{yes}-{text}")))
                    .label(label)
                    .when(!yes, |this| this.ghost())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(SettingsEvent::Permit(permit.clone(), yes))
                    })),
            )
            .into_any_element()
    }

    /// One list of permits with its title; nothing when it is empty.
    fn permit_list(
        &self,
        title: &'static str,
        about: &'static str,
        rows: Vec<AnyElement>,
        cx: &App,
    ) -> Option<Div> {
        let title = div().font_weight(FontWeight::SEMIBOLD).child(title);
        let about = div().text_sm().child(about);
        let about = about.text_color(cx.theme().muted_foreground);
        let head = v_flex().child(title).child(about);
        (!rows.is_empty()).then(|| v_flex().gap_3().child(head).children(rows))
    }

    fn set_vault(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if beyin::is_vault(&path) {
            self.vault = Some(path.clone());
            self.vault_message = None;
            self.installed_vault = Some(path.clone());
            cx.emit(SettingsEvent::Vault(Some(path)));
        } else {
            self.vault_message = Some(to_user::NO_NOTES_HERE.into());
        }
        cx.notify();
    }

    fn row(&self, ix: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let row = &self.rows[ix];
        let provider = row.provider;
        h_flex()
            .min_h(px(52.))
            .px_4()
            .gap_3()
            .when(ix > 0, |this| {
                this.border_t_1().border_color(cx.theme().border)
            })
            .child(dot(provider_color(provider)))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(provider.name()),
            )
            .map(|this| match row.found {
                true => this.child(self.model_menu(row, cx)),
                false => this.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(to_user::not_on_this_mac(provider.program())),
                ),
            })
    }

    fn model_menu(&self, row: &Row, cx: &mut Context<Self>) -> impl IntoElement {
        let provider = row.provider;
        let (models, note) = match &row.models {
            Some(Ok(models)) => (models.clone(), None),
            Some(Err(error)) => (Vec::new(), Some(error.clone())),
            None => (Vec::new(), Some(to_user::ASKING_MODELS.to_string())),
        };
        let chosen = row.model.clone();
        let known = models.iter().find(|model| model.id == chosen);
        let label = match known {
            Some(model) => model.name.clone(),
            None if chosen.is_empty() => to_user::own_choice(None),
            None => chosen.clone(),
        };
        let page = cx.entity().downgrade();
        Button::new(provider.name())
            .ghost()
            .label(label)
            .icon(IconName::ChevronDown)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                let menu = menu
                    .min_w(px(250.))
                    .max_h(px(380.))
                    .scrollable(true)
                    .check_side(Side::Right);
                let menu = match &note {
                    Some(note) => menu.label(note.clone()),
                    None => menu,
                };
                models.iter().fold(menu, |menu, model| {
                    let (page, id) = (page.clone(), model.id.clone());
                    let item = PopupMenuItem::new(model.name.clone()).checked(id == chosen);
                    menu.item(item.on_click(move |_, _, cx| {
                        page.update(cx, |page, cx| page.choose(provider, id.clone(), cx))
                            .ok();
                    }))
                })
            })
    }
}

impl Render for SettingsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let rows: Vec<_> = (0..self.rows.len())
            .map(|ix| self.row(ix, cx).into_any_element())
            .collect();
        let links: Vec<_> = (0..self.links.len())
            .map(|ix| self.link(ix, cx).into_any_element())
            .collect();
        let now = now_millis();
        let refused = self.permits.refused.iter().map(|refused| {
            let ago = to_user::ago(now.saturating_sub(refused.at));
            let about = [&refused.agent, &refused.job, &ago, &refused.reason];
            let about = about.into_iter().filter(|part| !part.is_empty());
            let about = about.map(String::as_str).collect::<Vec<_>>().join(" · ");
            self.permit_row(&refused.permit, Some(about), cx)
        });
        let refused = refused.collect();
        let allowed = self.permits.allowed.iter();
        let allowed = allowed.map(|permit| self.permit_row(permit, None, cx));
        let allowed = allowed.collect();
        let refused = self.permit_list(to_user::REFUSED, to_user::ABOUT_REFUSED, refused, cx);
        let allowed = self.permit_list(to_user::ALLOWED, to_user::ABOUT_ALLOWED, allowed, cx);
        let vault = match &self.vault {
            Some(path) => path.display().to_string(),
            None if self.installing => to_user::INSTALLING_NOTES.into(),
            None if self.installed_vault.is_some() => to_user::NOTES_OFF.into(),
            None => to_user::NOT_INSTALLED.into(),
        };
        div()
            .id("settings-page")
            .size_full()
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(640.))
                    .mx_auto()
                    .p_6()
                    .gap_8()
                    .child(
                        h_flex()
                            .justify_between()
                            .child(div().text_xl().child(to_user::SETTINGS))
                            .child(Button::new("close").label(to_user::DONE).on_click(
                                cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Close)),
                            )),
                    )
                    .child(
                        v_flex()
                            .gap_3()
                            .child(
                                v_flex()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(to_user::AGENTS),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(muted)
                                            .child(to_user::ABOUT_AGENTS),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .rounded(cx.theme().radius * 1.5)
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .children(rows),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_3()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(to_user::ASK_FIRST),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(muted)
                                            .child(to_user::ABOUT_ASKING),
                                    ),
                            )
                            .child(Switch::new("ask-first").checked(self.ask_first).on_click(
                                cx.listener(|this, ask: &bool, _, cx| {
                                    this.ask_first = *ask;
                                    cx.emit(SettingsEvent::AskFirst(*ask));
                                    cx.notify();
                                }),
                            )),
                    )
                    .children(refused)
                    .children(allowed)
                    .when(!links.is_empty(), |this| {
                        this.child(
                            v_flex()
                                .gap_3()
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(to_user::CONNECTIONS),
                                )
                                .children(links),
                        )
                    })
                    .child(
                        v_flex()
                            .gap_2()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(to_user::NOTES),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(muted)
                                    .child(to_user::ABOUT_NOTES),
                            )
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(div().flex_1().min_w_0().truncate().child(vault))
                                    .when(self.vault.is_some(), |this| {
                                        this.child(
                                            Button::new("clear-vault")
                                                .ghost()
                                                .label(to_user::REMOVE)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.vault = None;
                                                    cx.emit(SettingsEvent::Vault(None));
                                                    cx.notify();
                                                })),
                                        )
                                    })
                                    .when(self.vault.is_none(), |this| {
                                        let label = match self.installed_vault {
                                            Some(_) => to_user::USE,
                                            None => to_user::INSTALL,
                                        };
                                        this.child(
                                            Button::new("install-vault")
                                                .primary()
                                                .label(label)
                                                .loading(self.installing)
                                                .disabled(self.installing)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.install_vault(cx)
                                                })),
                                        )
                                    })
                                    .child(
                                        Button::new("pick-vault")
                                            .label(to_user::PICK_FOLDER)
                                            .on_click(
                                                cx.listener(|this, _, _, cx| this.pick_vault(cx)),
                                            ),
                                    ),
                            )
                            .when_some(self.vault_message.clone(), |this, message| {
                                this.child(
                                    div().text_sm().text_color(cx.theme().danger).child(message),
                                )
                            }),
                    ),
            )
    }
}
