use super::view::{dot, provider_color};
use crate::texts::to_user;
use crate::{
    agents::Agents,
    beyin,
    catalog::Catalog,
    login,
    model::{Engine, Provider, now_millis},
    models::Model,
    permits::{Permit, Permits},
    shelf::Area,
    store::Settings,
};
use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Side, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        menu::{DropdownMenu as _, PopupMenuItem},
        slider::{Slider, SliderEvent, SliderState},
        switch::Switch,
        v_flex,
    },
    prelude::FluentBuilder as _,
    *,
};
use std::{collections::HashMap, path::PathBuf};

const PATIENCE: [u32; 6] = [5, 10, 15, 30, 60, 120];
const SCAN_DEPTHS: [u32; 5] = [2, 3, 4, 6, 8];
const SCAN_ROWS: [u64; 5] = [100, 1000, 5000, 10_000, 100_000];
const SIDE_MOST: u64 = 1000;

pub enum SettingsEvent {
    AskFirst(bool),
    Background(bool, u32),
    SideAfter(u64),
    FileFolders(Vec<PathBuf>),
    AreaFolder(String, Option<PathBuf>),
    GoOnAtReset(bool),
    Scans((bool, u32), (bool, u64)),
    Permit(Permit, bool),
    Model(Provider, String),
    Effort(Provider, String),
    Vault(Option<PathBuf>),
    InstallVault,
    SignIn(String, String),
    Keys,
    Trash,
    Close,
}

pub type Offer = Result<Vec<Model>, String>;

struct Row {
    provider: Provider,
    engine: Engine,
    models: Option<Offer>,
    found: bool,
}

struct Link {
    name: String,
    url: String,
    signed_in: bool,
    waiting: bool,
    message: Option<SharedString>,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) enum Tab {
    Agents,
    Permits,
    Connections,
    Window,
}

pub struct SettingsPage {
    tab: Tab,
    links: Vec<Link>,
    rows: Vec<Row>,
    ask_first: bool,
    to_background: bool,
    background_after: u32,
    go_on_at_reset: bool,
    disk_scans: (bool, u32),
    table_scans: (bool, u64),
    side_after: u64,
    file_folders: Vec<PathBuf>,
    areas: Vec<Area>,
    side_slider: Entity<SliderState>,
    side_input: Entity<InputState>,
    _sides: [Subscription; 2],
    permits: Permits,
    vault: Option<PathBuf>,
    vault_message: Option<SharedString>,
    installed_vault: Option<PathBuf>,
    installing: bool,
}

impl EventEmitter<SettingsEvent> for SettingsPage {}

impl SettingsPage {
    pub fn new(
        (settings, areas): (Settings, Vec<Area>),
        agents: &Agents,
        (installed_vault, installing): (Option<PathBuf>, bool),
        permits: Permits,
        models: &HashMap<Provider, Offer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let after = settings.side_after.min(SIDE_MOST);
        let side_slider = cx.new(|_| {
            let slider = SliderState::new().min(0.).max(SIDE_MOST as f32).step(5.);
            slider.default_value(after as f32)
        });
        let side_input = cx.new(|cx| InputState::new(window, cx).default_value(after.to_string()));
        let sides = [
            cx.subscribe_in(&side_slider, window, |this, _, event, window, cx| {
                let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
                this.side_after = value.end().round() as u64;
                let words = this.side_after.to_string();
                this.side_input
                    .update(cx, |input, cx| input.set_value(words, window, cx));
                if let SliderEvent::Release(_) = event {
                    cx.emit(SettingsEvent::SideAfter(this.side_after));
                }
                cx.notify();
            }),
            cx.subscribe_in(&side_input, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::Focus) {
                    return;
                }
                if let Some(after) = this.side_after_typed(cx).filter(|a| *a != this.side_after) {
                    this.side_after = after;
                    this.side_slider
                        .update(cx, |slider, cx| slider.set_value(after as f32, window, cx));
                    cx.emit(SettingsEvent::SideAfter(after));
                }
                if !matches!(event, InputEvent::Change) {
                    let words = this.side_after.to_string();
                    this.side_input
                        .update(cx, |input, cx| input.set_value(words, window, cx));
                }
            }),
        ];
        let rows = Provider::ALL
            .into_iter()
            .map(|provider| Row {
                provider,
                engine: Engine {
                    model: settings.picks.model(provider),
                    effort: settings.picks.effort(provider),
                    fast: None,
                },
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
            tab: Tab::Agents,
            links,
            rows,
            ask_first: settings.ask_first,
            to_background: settings.to_background,
            background_after: settings.background_after,
            go_on_at_reset: settings.go_on_at_reset,
            disk_scans: (settings.stop_disk_scans, settings.scan_depth),
            table_scans: (settings.stop_table_scans, settings.scan_rows),
            side_after: after,
            file_folders: settings.file_folders,
            areas,
            side_slider,
            side_input,
            _sides: sides,
            permits,
            vault: settings.vault,
            vault_message: None,
            installed_vault,
            installing,
        }
    }

    pub(super) fn tab(&self) -> Tab {
        self.tab
    }

    pub(super) fn show_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        cx.notify();
    }

    pub fn show_window_tab(&mut self, cx: &mut Context<Self>) {
        self.tab = Tab::Window;
        cx.notify();
    }

    fn set_file_folders(&mut self, folders: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.file_folders = folders.clone();
        cx.emit(SettingsEvent::FileFolders(folders));
        cx.notify();
    }

    fn set_area_folder(&mut self, ix: usize, folder: Option<PathBuf>, cx: &mut Context<Self>) {
        if let Some(area) = self.areas.get_mut(ix) {
            area.folder = folder.clone();
            cx.emit(SettingsEvent::AreaFolder(area.id.clone(), folder));
            cx.notify();
        }
    }

    fn pick_area_folder(&mut self, ix: usize, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(to_user::PICK.into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                let folder = paths.into_iter().next();
                this.update(cx, |this, cx| this.set_area_folder(ix, folder, cx))
                    .ok();
            }
        })
        .detach();
    }

    fn add_file_folders(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some(to_user::PICK.into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            this.update(cx, |this, cx| {
                let mut folders = this.file_folders.clone();
                for path in paths {
                    if !folders.contains(&path) {
                        folders.push(path);
                    }
                }
                this.set_file_folders(folders, cx)
            })
            .ok();
        })
        .detach();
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

    fn link(&self, ix: usize, cx: &mut Context<Self>) -> Div {
        let link = &self.links[ix];
        let danger = cx.theme().danger;
        let state = match (link.waiting, link.signed_in) {
            (true, _) => to_user::APPROVE_IN_BROWSER,
            (_, true) => to_user::CONNECTED,
            (_, false) => to_user::SIGN_IN_NEEDED,
        };
        let about = match &link.message {
            Some(message) => div().text_color(danger).child(message.clone()),
            None => div().child(state),
        };
        let button = Button::new(("sign-in", ix))
            .label(if link.signed_in {
                to_user::SIGN_IN_AGAIN
            } else {
                to_user::SIGN_IN
            })
            .map(|this| match link.signed_in {
                true => this.ghost(),
                false => this.primary(),
            })
            .loading(link.waiting)
            .disabled(link.waiting)
            .on_click(cx.listener(move |this, _, _, cx| {
                let link = &mut this.links[ix];
                link.waiting = true;
                link.message = None;
                cx.emit(SettingsEvent::SignIn(link.name.clone(), link.url.clone()));
                cx.notify();
            }));
        line(
            link.name.clone(),
            Some(about.into_any_element()),
            button,
            cx,
        )
    }

    pub fn set_models(&mut self, provider: Provider, models: Offer, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.provider == provider) {
            row.models = Some(models);
        }
        cx.notify();
    }

    pub fn set_engine(&mut self, provider: Provider, engine: Engine, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.provider == provider) {
            row.engine = engine;
        }
        cx.notify();
    }

    pub fn set_permits(&mut self, permits: Permits, cx: &mut Context<Self>) {
        self.permits = permits;
        cx.notify();
    }

    fn permit_row(&self, permit: &Permit, about: Option<String>, cx: &mut Context<Self>) -> Div {
        let yes = about.is_some();
        let (kind, what) = to_user::permit_parts(permit);
        let label = match yes {
            true => to_user::ALWAYS_ALLOW,
            false => to_user::TAKE_BACK,
        };
        let about = match about {
            Some(about) => format!("{kind} · {about}"),
            None => kind.into(),
        };
        let id = SharedString::from(format!("permit-{yes}-{}", to_user::permit(permit)));
        let permit = permit.clone();
        let button = Button::new(id)
            .label(label)
            .when(!yes, |this| this.ghost())
            .on_click(
                cx.listener(move |_, _, _, cx| cx.emit(SettingsEvent::Permit(permit.clone(), yes))),
            );
        let what = div()
            .text_sm()
            .font_family(cx.theme().mono_font_family.clone())
            .line_clamp(4)
            .child(what);
        let about = div().truncate().child(about).into_any_element();
        line(what, Some(about), button, cx)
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

    fn row(&self, ix: usize, cx: &mut Context<Self>) -> Div {
        let row = &self.rows[ix];
        let provider = row.provider;
        let name = h_flex()
            .gap_3()
            .child(dot(provider_color(provider)))
            .child(provider.name());
        let model = match row.found {
            true => h_flex()
                .gap_1()
                .child(self.model_menu(row, cx))
                .children(self.effort_menu(row, cx))
                .into_any_element(),
            false => div()
                .text_sm()
                .text_color(cx.theme().danger)
                .child(to_user::not_on_this_mac(provider.program()))
                .into_any_element(),
        };
        line(name, None, model, cx)
    }

    fn set_background(&mut self, on: bool, after: u32, cx: &mut Context<Self>) {
        (self.to_background, self.background_after) = (on, after);
        cx.emit(SettingsEvent::Background(on, after));
        cx.notify();
    }

    fn patience_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (page, chosen) = (cx.entity().downgrade(), self.background_after);
        Button::new("background-after")
            .ghost()
            .label(to_user::seconds(chosen))
            .dropdown_caret(true)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                PATIENCE.into_iter().fold(menu, |menu, after| {
                    let page = page.clone();
                    let item = PopupMenuItem::new(to_user::seconds(after));
                    menu.item(item.checked(after == chosen).on_click(move |_, _, cx| {
                        page.update(cx, |page, cx| page.set_background(true, after, cx))
                            .ok();
                    }))
                })
            })
    }

    fn side_after_typed(&mut self, cx: &mut Context<Self>) -> Option<u64> {
        let typed = self.side_input.read(cx).value();
        Some(typed.trim().parse::<u64>().ok()?.min(SIDE_MOST))
    }

    fn side_control(&self, cx: &App) -> impl IntoElement {
        h_flex()
            .flex_shrink_0()
            .gap_3()
            .child(
                Slider::new(&self.side_slider)
                    .accessibility_label(to_user::SIDE_LISTS)
                    .w(px(180.)),
            )
            .child(
                Input::new(&self.side_input).small().w(px(84.)).suffix(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(to_user::MILLIS),
                ),
            )
    }

    fn effort_menu(&self, row: &Row, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let (provider, chosen) = (row.provider, row.engine.effort.clone());
        let models = row.models.as_ref()?.as_ref().ok()?;
        let model = models.iter().find(|m| m.is(&row.engine.model))?;
        let efforts = model.efforts.clone();
        if efforts.is_empty() {
            return None;
        }
        let page = cx.entity().downgrade();
        let button = Button::new(SharedString::from(format!("effort-{}", provider.name())))
            .ghost()
            .label(format!("{}: {}", to_user::EFFORT, to_user::effort(&chosen)))
            .dropdown_caret(true);
        Some(
            button.dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                efforts.iter().fold(menu, |menu, effort| {
                    let (page, level) = (page.clone(), effort.level.clone());
                    let item = PopupMenuItem::new(to_user::effort(&level));
                    menu.item(item.checked(level == chosen).on_click(move |_, _, cx| {
                        let event = SettingsEvent::Effort(provider, level.clone());
                        page.update(cx, |_, cx| cx.emit(event)).ok();
                    }))
                })
            }),
        )
    }

    fn model_menu(&self, row: &Row, cx: &mut Context<Self>) -> impl IntoElement {
        let provider = row.provider;
        let (models, note) = match &row.models {
            Some(Ok(models)) => (models.clone(), None),
            Some(Err(error)) => (Vec::new(), Some(error.clone())),
            None => (Vec::new(), Some(to_user::ASKING_MODELS.to_string())),
        };
        let chosen = row.engine.model.clone();
        let known = models.iter().find(|model| model.is(&chosen));
        let label = match known {
            Some(model) => model.name.clone(),
            None if chosen.is_empty() => to_user::NO_MODEL.into(),
            None => crate::models::label(&chosen),
        };
        let page = cx.entity().downgrade();
        Button::new(provider.name())
            .ghost()
            .label(label)
            .dropdown_caret(true)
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
                    let item = PopupMenuItem::new(model.name.clone()).checked(model.is(&chosen));
                    menu.item(item.on_click(move |_, _, cx| {
                        page.update(cx, |_, cx| {
                            cx.emit(SettingsEvent::Model(provider, id.clone()))
                        })
                        .ok();
                    }))
                })
            })
    }
}

fn line(
    title: impl IntoElement,
    about: Option<AnyElement>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    let muted = cx.theme().muted_foreground;
    h_flex()
        .min_h(px(56.))
        .px_4()
        .py_2()
        .gap_4()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(title)
                .children(about.map(|about| div().text_sm().text_color(muted).child(about))),
        )
        .child(div().flex_shrink_0().child(control))
}

fn part(title: &'static str, about: Option<&'static str>, lines: Vec<Div>, cx: &App) -> Div {
    let (border, muted) = (cx.theme().border, cx.theme().muted_foreground);
    let lines = lines
        .into_iter()
        .enumerate()
        .map(|(ix, line)| line.when(ix > 0, |this| this.border_t_1().border_color(border)));
    v_flex()
        .gap_2()
        .child(
            h_flex()
                .px_1()
                .gap_2()
                .text_sm()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                .children(about.map(|about| div().text_color(muted).child(about))),
        )
        .child(
            v_flex()
                .rounded(cx.theme().radius * 1.5)
                .border_1()
                .border_color(border)
                .children(lines),
        )
}

impl SettingsPage {
    fn tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let unsigned = self.links.iter().filter(|link| !link.signed_in).count();
        let tabs = [
            (Tab::Agents, to_user::AGENTS, 0),
            (Tab::Permits, to_user::PERMITS, self.permits.refused.len()),
            (Tab::Connections, to_user::CONNECTIONS, unsigned),
            (Tab::Window, to_user::WINDOW, 0),
        ];
        let (muted, chosen) = (cx.theme().muted_foreground, cx.theme().secondary);
        h_flex().gap_1().children(tabs.map(|(tab, name, count)| {
            let here = self.tab == tab;
            h_flex()
                .id(name)
                .role(Role::Tab)
                .aria_label(name)
                .aria_selected(here)
                .h(px(32.))
                .px_3()
                .gap_2()
                .rounded(cx.theme().radius)
                .cursor_pointer()
                .map(|this| match here {
                    true => this.bg(chosen),
                    false => this
                        .text_color(muted)
                        .hover(|this| this.bg(chosen.opacity(0.5))),
                })
                .child(name)
                .when(count > 0, |this| {
                    this.child(div().text_xs().text_color(muted).child(count.to_string()))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.tab = tab;
                    cx.notify();
                }))
        }))
    }

    fn agents_tab(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let rows = (0..self.rows.len()).map(|ix| self.row(ix, cx)).collect();
        let models = part(to_user::MODELS, Some(to_user::ABOUT_MODELS), rows, cx);
        let switch = Switch::new("to-background").checked(self.to_background);
        let switch = switch.on_click(cx.listener(|this, on: &bool, _, cx| {
            this.set_background(*on, this.background_after, cx)
        }));
        let menu = self
            .to_background
            .then(|| self.patience_menu(cx).into_any_element());
        let background = line(
            to_user::TO_BACKGROUND,
            Some(to_user::about_background(self.to_background).into_any_element()),
            h_flex().gap_3().children(menu).child(switch),
            cx,
        );
        let switch = Switch::new("go-on-at-reset").checked(self.go_on_at_reset);
        let switch = switch.on_click(cx.listener(|this, on: &bool, _, cx| {
            this.go_on_at_reset = *on;
            cx.emit(SettingsEvent::GoOnAtReset(*on));
            cx.notify();
        }));
        let go_on = line(
            to_user::GO_ON_AT_RESET,
            Some(to_user::about_going_on(self.go_on_at_reset).into_any_element()),
            switch,
            cx,
        );
        vec![
            models,
            part(to_user::AT_WORK, None, vec![background, go_on], cx),
        ]
    }

    fn scan_line<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        (title, about): (&'static str, &'static str),
        (on, chosen, choices): (bool, T, &'static [T]),
        name: fn(T) -> String,
        set: fn(&mut Self, bool, T),
        cx: &mut Context<Self>,
    ) -> Div {
        let switch = Switch::new(id).checked(on);
        let switch = switch.on_click(cx.listener(move |this, on: &bool, _, cx| {
            set(this, *on, chosen);
            this.scans_changed(cx);
        }));
        let page = cx.entity().downgrade();
        let menu = on.then(|| {
            Button::new(SharedString::from(format!("{id}-most")))
                .ghost()
                .label(name(chosen))
                .dropdown_caret(true)
                .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                    choices.iter().copied().fold(menu, |menu, choice| {
                        let page = page.clone();
                        let item = PopupMenuItem::new(name(choice)).checked(choice == chosen);
                        menu.item(item.on_click(move |_, _, cx| {
                            page.update(cx, |page, cx| {
                                set(page, true, choice);
                                page.scans_changed(cx);
                            })
                            .ok();
                        }))
                    })
                })
        });
        let control = h_flex().gap_3().children(menu).child(switch);
        line(title, Some(about.into_any_element()), control, cx)
    }

    fn scans_changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(SettingsEvent::Scans(self.disk_scans, self.table_scans));
        cx.notify();
    }

    fn scans(&self, cx: &mut Context<Self>) -> Div {
        let (disk, depth) = self.disk_scans;
        let (table, rows) = self.table_scans;
        let lines = vec![
            self.scan_line(
                "stop-disk-scans",
                (to_user::STOP_DISK_SCANS, to_user::about_disk_scans(disk)),
                (disk, depth, &SCAN_DEPTHS),
                to_user::folders,
                |this, on, depth| this.disk_scans = (on, depth),
                cx,
            ),
            self.scan_line(
                "stop-table-scans",
                (to_user::STOP_TABLE_SCANS, to_user::about_table_scans(table)),
                (table, rows, &SCAN_ROWS),
                to_user::rows,
                |this, on, rows| this.table_scans = (on, rows),
                cx,
            ),
        ];
        let about = Some(to_user::ABOUT_WIDE_SCANS);
        part(to_user::WIDE_SCANS, about, lines, cx)
    }

    fn permits_tab(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let switch = Switch::new("ask-first").checked(self.ask_first);
        let switch = switch.on_click(cx.listener(|this, ask: &bool, _, cx| {
            this.ask_first = *ask;
            cx.emit(SettingsEvent::AskFirst(*ask));
            cx.notify();
        }));
        let ask_first = line(
            to_user::ASK_FIRST,
            Some(to_user::about_asking(self.ask_first).into_any_element()),
            switch,
            cx,
        );
        let mut parts = vec![
            part(to_user::AT_WORK, None, vec![ask_first], cx),
            self.scans(cx),
        ];
        let now = now_millis();
        let refused = self.permits.refused.iter().map(|refused| {
            let ago = to_user::ago(now.saturating_sub(refused.at));
            let about = [&refused.agent, &refused.job, &ago, &refused.reason];
            let about = about.into_iter().filter(|part| !part.is_empty());
            let about = about.map(String::as_str).collect::<Vec<_>>().join(" · ");
            self.permit_row(&refused.permit, Some(about), cx)
        });
        let refused: Vec<_> = refused.collect();
        let allowed = self.permits.allowed.iter();
        let allowed: Vec<_> = allowed.map(|p| self.permit_row(p, None, cx)).collect();
        for (title, about, rows) in [
            (to_user::REFUSED, to_user::ABOUT_REFUSED, refused),
            (to_user::ALLOWED, to_user::ABOUT_ALLOWED, allowed),
        ] {
            if !rows.is_empty() {
                parts.push(part(title, Some(about), rows, cx));
            }
        }
        parts
    }

    fn connections_tab(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let links: Vec<_> = (0..self.links.len()).map(|ix| self.link(ix, cx)).collect();
        let vault = match &self.vault {
            Some(path) => path.display().to_string(),
            None if self.installing => to_user::INSTALLING_NOTES.into(),
            None if self.installed_vault.is_some() => to_user::NOTES_OFF.into(),
            None => to_user::NOT_INSTALLED.into(),
        };
        let about = match self.vault_message.clone() {
            Some(message) => div().text_color(cx.theme().danger).child(message),
            None => div().child(to_user::ABOUT_NOTES),
        };
        let buttons = h_flex()
            .gap_2()
            .map(|this| match self.vault {
                Some(_) => this.child(
                    Button::new("clear-vault")
                        .ghost()
                        .label(to_user::REMOVE)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.vault = None;
                            cx.emit(SettingsEvent::Vault(None));
                            cx.notify();
                        })),
                ),
                None => this.child(
                    Button::new("install-vault")
                        .primary()
                        .label(match self.installed_vault {
                            Some(_) => to_user::USE,
                            None => to_user::INSTALL,
                        })
                        .loading(self.installing)
                        .disabled(self.installing)
                        .on_click(cx.listener(|this, _, _, cx| this.install_vault(cx))),
                ),
            })
            .child(
                Button::new("pick-vault")
                    .label(to_user::PICK_FOLDER)
                    .on_click(cx.listener(|this, _, _, cx| this.pick_vault(cx))),
            );
        let vault = div().truncate().child(vault);
        let vault = line(vault, Some(about.into_any_element()), buttons, cx);
        let mut parts = Vec::new();
        if !links.is_empty() {
            parts.push(part(to_user::SERVICES, None, links, cx));
        }
        parts.push(part(to_user::NOTES, None, vec![vault], cx));
        parts
    }

    fn window_tab(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let sides = line(
            to_user::SIDE_LISTS,
            Some(to_user::ABOUT_SIDES.into_any_element()),
            self.side_control(cx),
            cx,
        );
        let folders = self.file_folders.iter().enumerate().map(|(ix, folder)| {
            let remove = Button::new(("remove-file-folder", ix))
                .ghost()
                .label(to_user::REMOVE)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut folders = this.file_folders.clone();
                    folders.remove(ix);
                    this.set_file_folders(folders, cx)
                }));
            let path = div().truncate().child(folder.display().to_string());
            line(path, None, remove, cx)
        });
        let mut folders: Vec<_> = folders.collect();
        let add = Button::new("add-file-folder")
            .label(to_user::ADD_FOLDER)
            .on_click(cx.listener(|this, _, _, cx| this.add_file_folders(cx)));
        let note = match self.file_folders.is_empty() {
            true => to_user::NO_FILE_FOLDERS,
            false => "",
        };
        folders.push(line(note, None, add, cx));
        let areas = self.areas.iter().enumerate().map(|(ix, area)| {
            let muted = cx.theme().muted_foreground;
            let folder = area.folder.as_ref().map(|f| f.display().to_string());
            let folder = folder.unwrap_or_else(|| to_user::LAST_FOLDER.into());
            let folder = div().truncate().text_color(muted).child(folder);
            let pick = Button::new(("pick-area-folder", ix))
                .label(to_user::PICK_FOLDER)
                .on_click(cx.listener(move |this, _, _, cx| this.pick_area_folder(ix, cx)));
            let remove = area.folder.is_some().then(|| {
                Button::new(("remove-area-folder", ix))
                    .ghost()
                    .label(to_user::REMOVE)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_area_folder(ix, None, cx)))
            });
            let buttons = h_flex().gap_2().children(remove).child(pick);
            line(
                area.name.clone(),
                Some(folder.into_any_element()),
                buttons,
                cx,
            )
        });
        let areas: Vec<_> = areas.collect();
        let about = Some(to_user::ABOUT_AREA_FOLDERS);
        vec![
            part(to_user::AREA_FOLDERS, about, areas, cx),
            part(to_user::FILE_FOLDERS, None, folders, cx),
            part(to_user::SIDES, None, vec![sides], cx),
        ]
    }
}

impl Render for SettingsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let parts = match self.tab {
            Tab::Agents => self.agents_tab(cx),
            Tab::Permits => self.permits_tab(cx),
            Tab::Connections => self.connections_tab(cx),
            Tab::Window => self.window_tab(cx),
        };
        let column = || v_flex().w_full().max_w(px(680.)).mx_auto().px_6();
        let close = Button::new("close").label(to_user::DONE);
        v_flex()
            .size_full()
            .child(
                column()
                    .pt_6()
                    .pb_4()
                    .gap_4()
                    .child(
                        h_flex()
                            .justify_between()
                            .gap_2()
                            .child(div().flex_1().text_xl().child(to_user::SETTINGS))
                            .child(
                                Button::new("keys").ghost().label(to_user::KEYS).on_click(
                                    cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Keys)),
                                ),
                            )
                            .child(
                                Button::new("trash").ghost().label(to_user::TRASH).on_click(
                                    cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Trash)),
                                ),
                            )
                            .child(close.on_click(
                                cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Close)),
                            )),
                    )
                    .child(self.tabs(cx)),
            )
            .child(
                div()
                    .id(("settings-page", self.tab as usize))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(column().pt_2().pb_6().gap_6().children(parts)),
            )
    }
}
