mod aside;
pub mod desk;
mod engine;
mod fields;
mod folds;
mod gauge;
mod glide;
mod halves;
mod list;
mod notes;
mod recents;
mod screen;
mod scroll;
mod search;
mod settings;
mod show;
mod team;
mod unfold;
mod view;

use crate::texts::{to_model, to_user};
use crate::{
    agents::{self, Agents, Event, Request},
    alarm,
    alarm::Alarm,
    approval::{self, Arrived, Pending},
    attach, beyin, figure,
    find::{self, Found, Query},
    follow::{self, Follow, Offer},
    island::{self, Island, Press},
    limits::{self, Limit},
    link::{self, Target},
    login,
    mascot::{self, Mood},
    model::{
        Answer, AnswerStatus, Drawing, Engine, Job, Note, Picks, Provider, Session, Step, Tool,
        Turn, Waiting, Way, now_millis, title_from,
    },
    models::{self, Model},
    permits::{self, Permit, Permits, Refused},
    shelf::Shelf,
    store::{Settings, Store},
    watch::{self, Watch},
};
use folds::Folds;
use gpui_kit::{
    component::{
        Theme,
        input::{InputEvent, InputState, TextareaState},
        text::TextViewState,
    },
    *,
};
use list::{Naming, Row};
use notes::{NotesEvent, NotesPage};
pub use screen::Screen;
use settings::{SettingsEvent, SettingsPage};
use show::Show;
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap, HashSet},
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{runtime::Handle, task::AbortHandle};

actions!(
    masa,
    [
        NewJob,
        ToggleSplit,
        OtherHalf,
        ParkThought,
        PreviousTurn,
        NextTurn,
        EarlierTurn,
        LaterTurn,
        EarlierJob,
        LaterJob,
        OpenFirst,
        OpenSecond,
        OpenThird,
        NextWaiting,
        PreviousJob,
        NextJob,
        OpenSettings,
        StopAnswers,
        ToggleClaude,
        ToggleChatgpt,
        ToggleGemini,
        AllowAction,
        FindJob,
        Escape,
        ToggleList,
        ListUp,
        ListDown,
        ResultUp,
        ResultDown,
        ListIn,
        ListOut,
        ListOpen,
        ListNextArea,
        ListPreviousArea,
        ListHold,
        ListPutDown,
        ListRaise,
        ListLower,
        ListAreaLeft,
        ListAreaRight,
        ListRename,
        ListTrash,
        ListNew,
        ListPin,
        RenameArea,
        NewProject,
        NewArea,
        TrashJob,
        RestoreJob,
        DenyAction,
        SaveAnswer,
        CopyAnswer,
        RetryAnswer,
        MergeAnswers,
        CheckWithClaude,
        CheckWithChatgpt,
        CheckWithGemini,
        PickFolder,
        PickFiles,
        ToTheEnd,
        ToggleLimits,
        ShowKeys,
        AskHelper,
        ToggleStage,
        PreviousPicture,
        NextPicture,
        ArrowLeft,
        ArrowRight,
        LaterReminder,
        DropReminder,
        Quit
    ]
);

const ISLAND_APART: Duration = Duration::from_secs(1);
const MODELS_APART: u64 = 6 * 60 * 60 * 1000;
const HOVER: Duration = Duration::from_millis(180);
const WATCH: Duration = Duration::from_secs(3);
const TEND: Duration = Duration::from_secs(1);
/// Milliseconds.
const LIMITS_FRESH: u64 = 30 * 1000;
const LIMITS_APART: u64 = 5 * 60 * 1000;
const NEARLY_FULL: u32 = 80;
const CHECK: Duration = Duration::from_secs(60);
const HELPER: &str = "maskot";
const CHEER: Duration = Duration::from_secs(4);
/// Longer than the key repeat delay.
const HELD: Duration = Duration::from_millis(600);
const DOUBLE_TAP: Duration = Duration::from_millis(400);

const LIST: Option<&str> = Some("RailList");

pub fn follow_system(window: &mut Window, cx: &mut App) {
    Theme::sync_system_appearance(Some(window), cx);
    Theme::update(cx, |theme| {
        theme.selection = hsla(0.6, 0.9, 0.6, 0.45);
        theme.focus_ring = false;
    });
}

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-n", NewJob, None),
        KeyBinding::new("cmd-e", ToggleSplit, None),
        KeyBinding::new("ctrl-tab", OtherHalf, None),
        KeyBinding::new("cmd-enter", AllowAction, None),
        KeyBinding::new("cmd-f", FindJob, None),
        KeyBinding::new("escape", Escape, None),
        // Otherwise Escape stops the agent instead of closing the menu.
        KeyBinding::new("escape", gpui_kit::base::actions::Cancel, Some("PopupMenu")),
        KeyBinding::new("cmd-shift-backspace", TrashJob, None),
        KeyBinding::new("cmd-l", ToggleList, None),
        KeyBinding::new("cmd-shift-n", NewProject, None),
        KeyBinding::new("cmd-alt-n", NewArea, None),
        KeyBinding::new("up", ListUp, LIST),
        KeyBinding::new("down", ListDown, LIST),
        KeyBinding::new("down", ResultDown, Some("Search > Input")),
        KeyBinding::new("up", ResultUp, Some("Search > Input")),
        KeyBinding::new("right", ListIn, LIST),
        KeyBinding::new("left", ListOut, LIST),
        KeyBinding::new("enter", ListOpen, LIST),
        KeyBinding::new("space", ListOpen, LIST),
        KeyBinding::new("tab", ListNextArea, LIST),
        KeyBinding::new("shift-tab", ListPreviousArea, LIST),
        KeyBinding::new("cmd-x", ListHold, LIST),
        KeyBinding::new("cmd-v", ListPutDown, LIST),
        KeyBinding::new("alt-up", ListRaise, LIST),
        KeyBinding::new("alt-down", ListLower, LIST),
        KeyBinding::new("alt-left", ListAreaLeft, LIST),
        KeyBinding::new("alt-right", ListAreaRight, LIST),
        KeyBinding::new("cmd-n", ListNew, LIST),
        KeyBinding::new("cmd-p", ListPin, LIST),
        KeyBinding::new("cmd-r", ListRename, LIST),
        KeyBinding::new("cmd-alt-r", RenameArea, LIST),
        KeyBinding::new("cmd-shift-backspace", ListTrash, LIST),
        KeyBinding::new("cmd-shift-t", RestoreJob, None),
        KeyBinding::new("cmd-shift-enter", DenyAction, None),
        KeyBinding::new("cmd-s", SaveAnswer, None),
        KeyBinding::new("cmd-shift-c", CopyAnswer, None),
        KeyBinding::new("cmd-r", RetryAnswer, None),
        KeyBinding::new("cmd-b", MergeAnswers, None),
        KeyBinding::new("cmd-alt-1", CheckWithClaude, None),
        KeyBinding::new("cmd-alt-2", CheckWithChatgpt, None),
        KeyBinding::new("cmd-alt-3", CheckWithGemini, None),
        KeyBinding::new("cmd-o", PickFolder, None),
        KeyBinding::new("cmd-u", PickFiles, None),
        KeyBinding::new("cmd-down", ToTheEnd, None),
        KeyBinding::new("cmd-down", ToTheEnd, Some("Input")),
        KeyBinding::new("cmd-shift-l", ToggleLimits, None),
        KeyBinding::new("cmd-d", ToggleStage, None),
        KeyBinding::new("left", PreviousPicture, Some("Stage")),
        KeyBinding::new("right", NextPicture, Some("Stage")),
        KeyBinding::new("space", NextPicture, Some("Stage")),
        KeyBinding::new("cmd-g", AskHelper, None),
        KeyBinding::new("ctrl-0", LaterReminder, None),
        KeyBinding::new("ctrl-backspace", DropReminder, None),
        KeyBinding::new("cmd-/", ShowKeys, None),
        KeyBinding::new("cmd-k", ParkThought, None),
        // Only while the text box is empty; otherwise these move the cursor.
        KeyBinding::new("cmd-left", EarlierTurn, None),
        KeyBinding::new("cmd-right", LaterTurn, None),
        KeyBinding::new("left", ArrowLeft, Some("Input")),
        KeyBinding::new("right", ArrowRight, Some("Input")),
        KeyBinding::new("cmd-left", EarlierTurn, Some("Input")),
        KeyBinding::new("cmd-right", LaterTurn, Some("Input")),
        KeyBinding::new("cmd-shift-left", EarlierJob, None),
        KeyBinding::new("cmd-shift-right", LaterJob, None),
        KeyBinding::new("cmd-shift-left", EarlierJob, Some("Input")),
        KeyBinding::new("cmd-shift-right", LaterJob, Some("Input")),
        KeyBinding::new("cmd-alt-left", PreviousTurn, None),
        KeyBinding::new("cmd-alt-right", NextTurn, None),
        KeyBinding::new("ctrl-1", OpenFirst, None),
        KeyBinding::new("ctrl-2", OpenSecond, None),
        KeyBinding::new("ctrl-3", OpenThird, None),
        KeyBinding::new("cmd-j", NextWaiting, None),
        KeyBinding::new("cmd-[", PreviousJob, None),
        KeyBinding::new("cmd-]", NextJob, None),
        // Same physical keys on a Turkish Q layout.
        KeyBinding::new("cmd-ğ", PreviousJob, None),
        KeyBinding::new("cmd-ü", NextJob, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-.", StopAnswers, None),
        KeyBinding::new("cmd-1", ToggleClaude, None),
        KeyBinding::new("cmd-2", ToggleChatgpt, None),
        KeyBinding::new("cmd-3", ToggleGemini, None),
        KeyBinding::new("cmd-q", Quit, None),
    ]);
    cx.on_action(|_: &Quit, cx| cx.quit());
}

fn with_alarms(prompt: String, alarms: &[alarm::Alarm]) -> String {
    if alarms.is_empty() {
        return prompt;
    }
    let lines: Vec<_> = alarms.iter().take(5).map(|a| a.line()).collect();
    to_model::with_alarms(&lines.join("\n"), &prompt)
}

#[derive(Default)]
struct Place {
    scroll: ScrollHandle,
    loose: bool,
    moved: bool,
    /// When something in it was closed; it may be at its end again then.
    closed: Option<Instant>,
    size: Option<usize>,
    changed: Option<Instant>,
    /// Where it was scrolled to when the app was closed, until its text has its final height.
    back: Option<(Pixels, Option<Instant>)>,
}

impl Place {
    fn go_to_end(&mut self) {
        (self.loose, self.moved, self.size) = (false, false, Some(0));
        self.back = None;
    }
}

pub struct Backend {
    pub store: Store,
    pub agents: Agents,
    pub runtime: Handle,
    pub installed_vault: Option<PathBuf>,
}

fn note_id(key: &AnswerKey) -> String {
    format!("masa-{}-{}-{}", key.0, key.1, key.2)
}

struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Menu {
    Folders,
    Files,
    Engine,
    Limits,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum EnginePage {
    #[default]
    Effort,
    Models,
    OldModels,
    Others,
}

type Listed = (PathBuf, Option<Vec<PathBuf>>);

/// Job id, turn index, answer index.
type AnswerKey = (String, usize, usize);
type DrawingKey = (AnswerKey, usize);

#[derive(Clone)]
enum Piece {
    Text(Entity<TextViewState>, usize),
    Figure(DrawingKey),
    Choices(Vec<String>),
    Unfinished,
    Did(Range<usize>),
    Said(usize),
}

struct Running {
    task: AbortHandle,
    asides: async_channel::Sender<String>,
}

#[derive(Clone)]
struct RowDrag {
    row: Row,
    name: SharedString,
}

#[derive(Clone)]
struct AreaDrag {
    id: String,
    name: SharedString,
}

#[derive(Clone)]
struct CardDrag {
    key: AnswerKey,
    provider: Provider,
}

pub struct Workspace {
    backend: Backend,
    pub settings: Settings,
    jobs: Vec<Job>,
    selected: Option<String>,
    whole_prompt: bool,
    shown_note: Option<(Note, Entity<TextViewState>)>,
    escaped: Option<Instant>,
    composer: Entity<TextareaState>,
    limits: HashMap<Provider, Result<Vec<Limit>, String>>,
    limits_read_at: u64,
    permits: Permits,
    models: HashMap<Provider, Result<Vec<Model>, String>>,
    models_read_at: u64,
    engine_page: EnginePage,
    engine_of: Option<Provider>,
    /// Where the knob of the effort stood before.
    engine_turn: f32,
    engine_height: Rc<Cell<f32>>,
    /// Opened with a click: stays until a click elsewhere.
    menu_held: bool,
    menu: Option<Menu>,
    folder_tab: usize,
    file_tab: usize,
    over_button: Option<Menu>,
    over_menu: bool,
    menu_waits: Option<Task<()>>,
    folder_choices: Vec<(String, Vec<PathBuf>)>,
    recent_files: Option<Vec<Listed>>,
    /// Pictures are attached as a copy, so the listed file is kept with it.
    picked: HashMap<PathBuf, PathBuf>,
    watches: Vec<Watch>,
    looking_at: HashSet<String>,
    attached: Vec<PathBuf>,
    written: HashMap<AnswerKey, Vec<Piece>>,
    picks: HashMap<AnswerKey, BTreeMap<usize, usize>>,
    shows: HashMap<DrawingKey, Entity<Show>>,
    floor: show::Floor,
    running: HashMap<AnswerKey, Running>,
    open_steps: HashSet<(AnswerKey, usize, bool)>,
    step_moves: HashMap<(AnswerKey, usize, bool), unfold::Move>,
    to_check: HashMap<AnswerKey, Option<String>>,
    being_named: HashSet<String>,
    places: HashMap<AnswerKey, Place>,
    picked_in: Option<String>,
    toasts: Vec<aside::Toast>,
    reply_box: Entity<InputState>,
    peeking: Option<bool>,
    recents: recents::Recents,
    talk: desk::Talk,
    talk_box: Entity<InputState>,
    talk_open: bool,
    desk_tab: Cell<Option<desk::Group>>,
    tab_places: desk::TabPlaces,
    tabs_left: Rc<Cell<f32>>,
    rows_scroll: ScrollHandle,
    alarms: Vec<Alarm>,
    settings_page: Option<(Entity<SettingsPage>, Subscription)>,
    notes_page: Option<(Entity<NotesPage>, Subscription)>,
    notice: Option<SharedString>,
    viewing: Option<usize>,
    open_card: Option<usize>,
    previous_card: Option<usize>,
    rail_open: bool,
    rail_waits: Option<Task<()>>,
    shelf: Shelf,
    navigating: bool,
    cursor: Option<Row>,
    held: Option<Row>,
    naming: Option<Naming>,
    name: Entity<InputState>,
    rail_focus: FocusHandle,
    rail_folds: Folds,
    desk_scroll: ScrollHandle,
    search: Entity<InputState>,
    searching: bool,
    search_cursor: usize,
    search_scroll: ScrollHandle,
    /// `None` while the messages are still being read.
    found: Option<HashMap<String, Found>>,
    search_waits: Option<(Task<()>, StopOnDrop)>,
    show_trash: bool,
    stage: Option<DrawingKey>,
    stage_focus: FocusHandle,
    desk_focus: FocusHandle,
    pictures: HashMap<DrawingKey, usize>,
    touched: Option<DrawingKey>,
    follow: Follow,
    looking: bool,
    alarms_missed: u32,
    moods: HashMap<Mood, Arc<RenderImage>>,
    still: Option<Arc<RenderImage>>,
    happy: Option<Task<()>>,
    waving: Option<Task<()>>,
    show_keys: bool,
    modifiers: Modifiers,
    tapped: Option<Instant>,
    dragging: Option<CardDrag>,
    questions: Vec<Pending>,
    away: Vec<team::Away>,
    boards: team::Boards,
    board_scroll: ScrollHandle,
    crew: Option<team::Crew>,
    prompt_shown: &'static str,
    writes_to: Option<String>,
    answers_post: Option<u64>,
    new_folder: Option<PathBuf>,
    new_in: Option<String>,
    new_draft: String,
    new_picks: Option<Picks>,
    installing_vault: bool,
    window_active: bool,
    other: Option<halves::Half>,
    right: bool,
    over_right: bool,
    /// Whether the half being drawn is the one in use.
    in_use: bool,
    refocus: bool,
    /// Of the half being drawn.
    wide: f32,
    /// As it was written to the disk last.
    screen: Screen,
    /// Chats that went on by themselves after this start.
    taken_up: Vec<String>,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub fn new(backend: Backend, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut problems = Vec::new();
        let mut settings = backend.store.settings().unwrap_or_else(|error| {
            problems.push(to_user::settings_unreadable(&error));
            Settings::default()
        });
        if settings.picks.targets.is_empty() {
            let mut found = Provider::ALL.into_iter().filter(|p| backend.agents.has(*p));
            settings.picks.targets.extend(found.next());
        }
        let usable = settings.vault.as_deref().is_some_and(beyin::is_vault);
        if !usable && !settings.vault_off && backend.installed_vault.is_some() {
            settings.vault = backend.installed_vault.clone();
            if let Err(error) = backend.store.save_settings(&settings) {
                problems.push(to_user::settings_not_saved(&error));
            }
        }
        let (jobs, unreadable) = backend.store.jobs().unwrap_or_else(|error| {
            problems.push(to_user::jobs_unreadable(&error));
            Default::default()
        });
        if !unreadable.is_empty() {
            problems.push(to_user::job_files_unreadable(unreadable.len()));
        }
        let (composer, writes) = halves::message_box(window, cx);
        composer.update(cx, |state, cx| state.focus(window, cx));
        let talk_box =
            cx.new(|cx| InputState::new(window, cx).placeholder(to_user::TALK_TO_HELPER));
        let reply_box = cx.new(|cx| InputState::new(window, cx).placeholder(to_user::REPLY_HERE));
        let alarms = alarm::known(backend.store.root());
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(to_user::FIND_JOB));
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(to_user::NAME));
        let mut shelf = backend.store.shelf().unwrap_or_else(|error| {
            problems.push(to_user::shelf_unreadable(&error));
            Shelf::default()
        });
        let before = shelf.clone();
        let kept = jobs.iter().filter(|j| j.is_listed());
        kept.for_each(|job| shelf.settle(job));
        if shelf != before
            && let Err(error) = backend.store.save_shelf(&shelf)
        {
            problems.push(to_user::shelf_not_saved(&error));
        }
        let subscriptions = vec![
            cx.subscribe_in(&name, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    this.finish_naming(true, cx);
                    this.enter_list(window, cx);
                }
                InputEvent::Blur => this.finish_naming(true, cx),
                _ => {}
            }),
            cx.subscribe_in(
                &talk_box,
                window,
                |this, _, event, window, cx| match event {
                    InputEvent::Change => cx.notify(),
                    InputEvent::PressEnter { .. } => this.submit_talk(window, cx),
                    _ => {}
                },
            ),
            cx.subscribe_in(&reply_box, window, |this, _, event, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.submit_reply(window, cx);
                }
            }),
            cx.subscribe_in(&search, window, |this, _, event, window, cx| match event {
                InputEvent::Change => this.search_messages(cx),
                InputEvent::PressEnter { .. } => this.open_result(this.search_cursor, window, cx),
                _ => {}
            }),
            writes,
            cx.observe_keystrokes(|this, event, _, _| {
                // GPUI reports a lone ⌘ press as a key named "platform".
                if event.keystroke.key != "platform" {
                    this.tapped = None;
                }
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                this.window_active = window.is_window_active();
                if !this.window_active {
                    this.mouse_left(cx);
                }
                this.mark_seen(cx);
            }),
        ];
        Self::listen_for_questions(&backend, cx);
        let mut follow = Follow::load(backend.store.root());
        follow.drop_stale(&jobs);
        let permits = Permits::load(backend.store.root());
        let new_folder = shelf.new_folder(&jobs);
        let mut workspace = Self {
            recents: recents::Recents::load(&backend.store),
            backend,
            settings,
            jobs,
            selected: None,
            composer,
            attached: Vec::new(),
            limits: HashMap::new(),
            limits_read_at: 0,
            permits,
            models: HashMap::new(),
            models_read_at: 0,
            engine_page: EnginePage::Effort,
            engine_of: None,
            engine_turn: 0.,
            engine_height: Rc::default(),
            menu_held: false,
            menu: None,
            folder_tab: 0,
            file_tab: 0,
            over_button: None,
            over_menu: false,
            menu_waits: None,
            folder_choices: Vec::new(),
            recent_files: None,
            picked: HashMap::new(),
            watches: Vec::new(),
            looking_at: HashSet::new(),
            written: HashMap::new(),
            picks: HashMap::new(),
            shows: HashMap::new(),
            floor: Default::default(),
            running: HashMap::new(),
            open_steps: HashSet::new(),
            step_moves: HashMap::new(),
            to_check: HashMap::new(),
            being_named: HashSet::new(),
            places: HashMap::new(),
            picked_in: None,
            toasts: Vec::new(),
            reply_box,
            peeking: None,
            talk: desk::Talk::default(),
            talk_box,
            talk_open: false,
            desk_tab: Cell::default(),
            tab_places: Default::default(),
            tabs_left: Rc::default(),
            rows_scroll: ScrollHandle::new(),
            alarms,
            settings_page: None,
            notes_page: None,
            notice: (!problems.is_empty()).then(|| problems.join(" ").into()),
            viewing: None,
            open_card: None,
            previous_card: None,
            rail_open: false,
            rail_waits: None,
            shelf,
            navigating: false,
            cursor: None,
            held: None,
            naming: None,
            name,
            rail_focus: cx.focus_handle(),
            rail_folds: Folds::default(),
            desk_scroll: ScrollHandle::new(),
            search,
            searching: false,
            search_cursor: 0,
            search_scroll: ScrollHandle::new(),
            found: Some(HashMap::new()),
            search_waits: None,
            show_trash: false,
            stage: None,
            whole_prompt: false,
            shown_note: None,
            escaped: None,
            stage_focus: cx.focus_handle(),
            desk_focus: cx.focus_handle(),
            pictures: HashMap::new(),
            touched: None,
            follow,
            looking: false,
            alarms_missed: 0,
            moods: HashMap::new(),
            still: None,
            happy: None,
            waving: None,
            show_keys: false,
            modifiers: Modifiers::none(),
            tapped: None,
            dragging: None,
            questions: Vec::new(),
            away: Vec::new(),
            boards: Default::default(),
            board_scroll: ScrollHandle::new(),
            crew: None,
            prompt_shown: to_user::PROMPT,
            writes_to: None,
            answers_post: None,
            new_folder,
            new_in: None,
            new_draft: String::new(),
            new_picks: None,
            installing_vault: false,
            window_active: window.is_window_active(),
            other: None,
            right: false,
            over_right: false,
            in_use: true,
            refocus: false,
            wide: 0.,
            screen: Screen::default(),
            taken_up: Vec::new(),
            _subscriptions: subscriptions,
        };
        workspace.split_as_before(window, cx);
        workspace
    }

    pub fn jobs(&self) -> &[Job] {
        &self.jobs
    }

    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub fn shows_keys(&self) -> bool {
        self.show_keys
    }

    pub fn notice(&self) -> Option<&SharedString> {
        self.notice.as_ref()
    }

    pub fn composer(&self) -> &Entity<TextareaState> {
        &self.composer
    }

    fn job(&self, id: &str) -> Option<&Job> {
        self.jobs.iter().find(|j| j.id == id)
    }

    fn job_mut(&mut self, id: &str) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|j| j.id == id)
    }

    fn selected_job(&self) -> Option<&Job> {
        self.job(self.selected.as_deref()?)
    }

    fn answer_mut(&mut self, key: &AnswerKey) -> Option<&mut Answer> {
        self.job_mut(&key.0)?
            .turns
            .get_mut(key.1)?
            .answers
            .get_mut(key.2)
    }

    fn has_agent(&self, provider: Provider) -> bool {
        self.backend.agents.has(provider)
    }

    fn listen_for_questions(backend: &Backend, cx: &mut Context<Self>) {
        let (tx, rx) = async_channel::unbounded();
        let root = backend.store.root().to_path_buf();
        let listener = backend.runtime.spawn(approval::listen(root, tx));
        cx.spawn(async move |this, cx| {
            while let Ok(arrived) = rx.recv().await {
                let told = this.update(cx, |this, cx| match arrived {
                    Arrived::Question(pending) => this.question_arrived(pending, cx),
                    Arrived::Errand(sent) => this.errand_arrived(sent, cx),
                });
                if told.is_err() {
                    listener.abort();
                    return;
                }
            }
            this.update(cx, |this, cx| this.show_notice(to_user::DOOR_FAILED, cx))
                .ok();
        })
        .detach();
    }

    fn toggle_stage(&mut self, cx: &mut Context<Self>) {
        self.stage = match self.stage {
            Some(_) => None,
            None => self.drawing_at_hand(cx),
        };
        cx.notify();
    }

    fn first_drawing(&self, cx: &App) -> Option<DrawingKey> {
        let (turn, job) = (self.viewed_turn()?, self.selected_job()?);
        let answers = job.turns[turn].answers.len();
        let open = self.open_card.filter(|ix| *ix < answers);
        let mut order = open.into_iter().chain(0..answers);
        order.find_map(|ix| {
            let key = ((job.id.clone(), turn, ix), 0);
            self.frame(&key, cx).map(|_| key)
        })
    }

    fn frame(&self, key: &DrawingKey, cx: &App) -> Option<(usize, usize)> {
        if let Some(show) = self.shows.get(key).map(|show| show.read(cx)) {
            return Some((show.at, show.steps()));
        }
        let now = self.pictures.get(key).copied().unwrap_or(0);
        Some((now, self.drawing(key)?.pictures.len()))
    }

    fn drawing(&self, (key, ix): &DrawingKey) -> Option<&Drawing> {
        self.job(&key.0)?
            .turns
            .get(key.1)?
            .answers
            .get(key.2)?
            .drawings
            .get(*ix)
    }

    fn step_picture(&mut self, key: DrawingKey, by: isize, cx: &mut Context<Self>) {
        let (now, count) = self.frame(&key, cx).unwrap_or_default();
        match now.checked_add_signed(by) {
            Some(next) if next < count => return self.show_picture(key, next, cx),
            _ => {
                let other = key.1.checked_add_signed(by).map(|ix| (key.0.clone(), ix));
                if let Some(other) = other.filter(|k| self.frame(k, cx).is_some()) {
                    if self.stage.is_some() {
                        self.stage = Some(other.clone());
                    }
                    self.touched = Some(other);
                }
            }
        }
        cx.notify();
    }

    fn show_picture(&mut self, key: DrawingKey, ix: usize, cx: &mut Context<Self>) {
        match self.shows.get(&key) {
            Some(show) => show.update(cx, |show, cx| show.go_to(ix, cx)),
            None => {
                self.pictures.insert(key.clone(), ix);
            }
        }
        self.touched = Some(key);
        cx.notify();
    }

    fn drawing_at_hand(&self, cx: &App) -> Option<DrawingKey> {
        let first = self.first_drawing(cx)?;
        let same_turn = |key: &DrawingKey| (&key.0.0, key.0.1) == (&first.0.0, first.0.1);
        let touched = self.touched.clone().filter(same_turn);
        Some(
            touched
                .filter(|k| self.frame(k, cx).is_some())
                .unwrap_or(first),
        )
    }

    fn arrow_picture(&mut self, by: isize, window: &Window, cx: &mut Context<Self>) {
        let writing = self.composer.focus_handle(cx).is_focused(window);
        match self.drawing_at_hand(cx) {
            Some(key) if writing && self.arrows_are_free(cx) => self.step_picture(key, by, cx),
            _ => cx.propagate(),
        }
    }

    pub fn shown_picture(&self, cx: &App) -> Option<usize> {
        Some(self.frame(&self.first_drawing(cx)?, cx)?.0)
    }

    pub fn staged_picture(&self, cx: &App) -> Option<usize> {
        Some(self.frame(self.stage.as_ref()?, cx)?.0)
    }

    fn step_stage(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(key) = self.stage.clone() {
            self.step_picture(key, by, cx);
        }
    }

    fn question_arrived(&mut self, mut pending: Pending, cx: &mut Context<Self>) {
        let ask_first = self.settings.ask_first;
        let allowed = self.permits.allows(&pending.question.permit);
        let Some(job) = self.job(&pending.question.job).filter(|j| j.is_running()) else {
            return;
        };
        if job.under.is_some() {
            let question = &mut pending.question;
            question.reason = to_user::asked_by(&job.title, &question.reason);
            question.job = self.head_of(&question.job);
        }
        let Some(job) = self.job_mut(&pending.question.job) else {
            return;
        };
        if !ask_first || allowed {
            pending.reply.send(true).ok();
            return;
        }
        job.asking = true;
        let text = to_user::permission_waits(&pending.question.reason);
        self.notify_user(Some(&pending.question.job), &text, cx);
        let id = pending.question.job.clone();
        self.questions.push(pending);
        self.add_toast(&id, cx);
        cx.notify();
    }

    pub fn question(&self) -> Option<&approval::Question> {
        let id = self.selected.as_ref()?;
        let mut questions = self.questions.iter();
        let pending = questions.find(|p| p.question.job == *id || p.from == *id);
        pending.map(|p| &p.question)
    }

    fn is_asked(&self, id: &str) -> bool {
        self.questions.iter().any(|p| p.question.job == id)
    }

    pub fn answer_question(&mut self, yes: bool, cx: &mut Context<Self>) {
        if let Some(id) = self.selected.clone() {
            self.answer_question_of(&id, yes, cx);
        }
    }

    fn answer_question_of(&mut self, id: &str, yes: bool, cx: &mut Context<Self>) {
        let mut questions = self.questions.iter();
        let Some(ix) = questions.position(|p| p.question.job == id || p.from == id) else {
            return;
        };
        let Pending {
            question, reply, ..
        } = self.questions.remove(ix);
        let id = question.job.as_str();
        reply.send(yes).ok();
        if !yes {
            self.note_refusal(id, question.agent, question.reason, question.permit, cx);
        }
        let more = self.is_asked(id);
        if let Some(job) = self.job_mut(id) {
            job.asking = more;
        }
        cx.notify();
    }

    pub fn start_island(&self, window: &Window, cx: &mut Context<Self>) {
        let (tx, presses) = async_channel::unbounded();
        let Some(mut island) = Island::open(tx) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            loop {
                let shown = this.read_with(cx, |this, _| this.island());
                let Ok(shown) = shown else {
                    return;
                };
                island.show(shown);
                cx.background_executor().timer(ISLAND_APART).await;
            }
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(press) = presses.recv().await {
                this.update_in(cx, |this, window, cx| this.pressed(press, window, cx))
                    .ok();
            }
        })
        .detach();
    }

    pub fn pressed(&mut self, press: Press, window: &mut Window, cx: &mut Context<Self>) {
        if press.kind == island::OPEN {
            let job = self.job(&press.job).map(|job| job.id.clone());
            cx.activate(true);
            window.activate_window();
            return self.select(job, window, cx);
        }
        let asked = self.job(&press.job).and_then(|job| self.asked_by(job));
        let known = asked.is_some_and(|asked| {
            asked.kind == press.kind
                && asked.token == press.token
                && asked.choices.contains(&press.value)
        });
        match press.kind.as_str() {
            _ if !known => {}
            island::ALLOW => {
                self.answer_question_of(&press.job, press.value == to_user::YES, cx);
            }
            _ => {
                self.reply_in(&press.job, None, press.value, cx);
                self.tidy_toasts();
            }
        }
    }

    fn note_refusal(
        &mut self,
        id: &str,
        agent: String,
        reason: String,
        permit: Permit,
        cx: &mut Context<Self>,
    ) {
        let job = self.job(id).map(|job| job.title.clone());
        self.permits.refuse(Refused {
            permit,
            agent,
            job: job.unwrap_or_default(),
            reason,
            at: now_millis(),
        });
        self.permits_changed(cx);
    }

    pub fn allow_for_good(&mut self, permit: &Permit, yes: bool, cx: &mut Context<Self>) {
        match yes {
            true => self.permits.allow(permit),
            false => self.permits.forget(permit),
        }
        self.permits_changed(cx);
    }

    pub fn permits(&self) -> &Permits {
        &self.permits
    }

    fn permits_changed(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = self.permits.save(self.backend.store.root()) {
            self.show_notice(to_user::settings_not_saved(&error), cx);
        }
        if let Some((page, _)) = &self.settings_page {
            let permits = self.permits.clone();
            page.update(cx, |page, cx| page.set_permits(permits, cx));
        }
        cx.notify();
    }

    fn drop_questions(&mut self, id: &str) {
        self.questions
            .retain(|p| p.question.job != id && p.from != id);
        let head = self.head_of(id);
        let asks = self.is_asked(&head);
        if let Some(job) = self.job_mut(&head) {
            job.asking = asks;
        }
    }

    fn folder(&self) -> Option<&PathBuf> {
        match self.selected_job() {
            Some(job) => job.folder.as_ref(),
            None => self.new_folder.as_ref(),
        }
    }

    /// Starts a chat where the one on the screen is, unless another area is shown.
    pub fn new_job(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let here = self.selected_job().map(|job| match &job.under {
            Some(under) => under.job.clone(),
            None => job.id.clone(),
        });
        let (folder, project) = match here.as_deref().and_then(|id| self.job(id)) {
            Some(job) => (job.folder.clone(), self.project_of(&job.id)),
            None => (self.new_folder.clone(), self.new_in.clone()),
        };
        let area = project.as_deref().and_then(|id| self.shelf.find(id));
        let elsewhere = area.is_some_and(|spot| spot.0 != self.shelf.area);
        self.show_trash = false;
        self.select(None, window, cx);
        if self.new_draft.is_empty() && !elsewhere {
            (self.new_folder, self.new_in) = (folder, project);
        }
    }

    /// Puts a job that is not started yet into the folder of the shown area.
    fn start_in_area(&mut self) {
        if self.selected.is_none() && self.new_in.is_none() {
            self.new_folder = self.shelf.new_folder(&self.jobs);
        }
    }

    pub fn show_folders_of(&mut self, area: usize, cx: &mut Context<Self>) {
        self.folder_tab = area;
        if self.selected.is_none() {
            self.new_in = None;
            self.show_area(area, cx);
            self.start_in_area();
        }
        cx.notify();
    }

    pub fn set_area_folder(&mut self, id: &str, folder: Option<PathBuf>, cx: &mut Context<Self>) {
        if let Some(area) = self.shelf.area_mut(id) {
            area.folder = folder;
            self.save_shelf(cx);
            self.start_in_area();
        }
    }

    pub fn set_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        match self.selected.clone() {
            Some(id) => {
                if let Some(job) = self
                    .job_mut(&id)
                    .filter(|j| j.folder.as_ref() != Some(&folder))
                {
                    job.folder = Some(folder);
                    // Sessions are bound to the folder they started in.
                    job.sessions.clear();
                }
                self.save_job(&id, cx);
                self.settle(&id, cx);
            }
            None => {
                self.new_folder = Some(folder);
                self.new_in = None;
            }
        }
        cx.notify();
    }

    pub fn take_in(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let (folders, files): (Vec<_>, Vec<_>) = paths.iter().partition(|p| p.is_dir());
        if let (Some(folder), true) = (folders.first(), files.is_empty()) {
            self.set_folder(folder.to_path_buf(), cx);
        }
        for file in files {
            let kept = attach::keep(self.backend.store.root(), file);
            self.attach(kept, cx);
        }
    }

    fn attach(&mut self, file: std::io::Result<PathBuf>, cx: &mut Context<Self>) {
        match file {
            Ok(file) if self.attached.contains(&file) => {}
            Ok(file) => self.attached.push(file),
            Err(error) => self.show_notice(to_user::not_attached(&error), cx),
        }
        cx.notify();
    }

    fn paste(&mut self, item: &ClipboardItem, cx: &mut Context<Self>) -> bool {
        let mut pictures = Vec::new();
        for entry in item.entries() {
            match entry {
                ClipboardEntry::ExternalPaths(paths) if !paths.paths().is_empty() => {
                    self.take_in(paths.paths(), cx);
                    return true;
                }
                ClipboardEntry::Image(image) => pictures.push(image),
                _ => {}
            }
        }
        // Copied text often includes an image of itself.
        if pictures.is_empty() || item.text().is_some_and(|text| !text.trim().is_empty()) {
            return false;
        }
        for image in pictures {
            let extension = image.format.extension();
            let kept = attach::save(self.backend.store.root(), extension, &image.bytes);
            self.attach(kept, cx);
        }
        true
    }

    fn read_models(&mut self, cx: &mut Context<Self>) {
        if now_millis() < self.models_read_at.saturating_add(MODELS_APART) {
            return;
        }
        self.models_read_at = now_millis();
        for provider in Provider::ALL.into_iter().filter(|p| self.has_agent(*p)) {
            let agents = self.backend.agents.clone();
            let work = self
                .backend
                .runtime
                .spawn(async move { models::read(&agents, provider).await });
            cx.spawn(async move |this, cx| {
                let models = work.await.map_err(Into::into).flatten();
                let models = models.map_err(|error: anyhow::Error| format!("{error:#}"));
                this.update(cx, |this, cx| {
                    let own = models.iter().flatten().find(|model| model.own);
                    let own = own.map(|own| own.id.clone());
                    if models.is_ok() || !matches!(this.models.get(&provider), Some(Ok(_))) {
                        if let Some((page, _)) = &this.settings_page {
                            let models = models.clone();
                            page.update(cx, |page, cx| page.set_models(provider, models, cx));
                        }
                        this.models.insert(provider, models);
                    }
                    let usual = this.settings.picks.clone();
                    if let Some(own) = own.filter(|_| usual.model(provider).is_empty()) {
                        let put = |this: &Self, p: &mut Picks| this.put_model(p, provider, own);
                        this.set_usual(provider, put, cx);
                    }
                    let effort = this.engine_in(&this.settings.picks, provider).effort;
                    if usual.effort(provider).is_empty() && !effort.is_empty() {
                        let put = |this: &Self, p: &mut Picks| this.put_effort(p, provider, effort);
                        this.set_usual(provider, put, cx);
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    pub fn open_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.menu = Some(menu);
        (self.over_menu, self.menu_held) = (false, false);
        match menu {
            Menu::Folders => self.list_folders(),
            Menu::Files => self.read_recent_files(cx),
            Menu::Engine => {
                (self.engine_page, self.engine_of) = (EnginePage::Effort, None);
                self.engine_turn = 0.;
                self.engine_height.set(0.);
                self.read_models(cx);
                self.read_limits(LIMITS_FRESH, cx);
            }
            Menu::Limits => self.read_limits(LIMITS_FRESH, cx),
        }
        cx.notify();
    }

    pub fn point_at_button(&mut self, menu: Menu, over: bool, cx: &mut Context<Self>) {
        if over {
            self.over_button = Some(menu);
        } else if self.over_button == Some(menu) {
            self.over_button = None;
        }
        self.update_menu(cx);
    }

    pub fn point_at_menu(&mut self, over: bool, cx: &mut Context<Self>) {
        self.over_menu = over;
        self.update_menu(cx);
    }

    fn update_menu(&mut self, cx: &mut Context<Self>) {
        self.menu_waits = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOVER).await;
            this.update(cx, |this, cx| {
                if this.menu_held {
                    return;
                }
                let open = this.menu.filter(|_| this.over_menu);
                let open = this.over_button.or(open);
                if this.menu != open {
                    if open.is_some() && this.mouse_is_over_other() {
                        this.turn_to_other(cx);
                    }
                    match open {
                        Some(menu) => this.open_menu(menu, cx),
                        None => this.close_menu(),
                    }
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    fn list_folders(&mut self) {
        self.folder_choices = self.shelf.folders();
        let current = self.folder();
        let mut areas = self.folder_choices.iter();
        let here = areas.position(|(_, folders)| folders.iter().any(|f| Some(f) == current));
        self.folder_tab = here.unwrap_or(self.shelf.area);
    }

    fn read_recent_files(&mut self, cx: &mut Context<Self>) {
        let folders = self.settings.file_folders.clone();
        let known = self.recent_files.iter().flatten().map(|(f, _)| f);
        if !known.eq(&folders) {
            self.recent_files = None;
        }
        let work = self.backend.runtime.spawn_blocking(move || {
            let read = folders.into_iter().map(|folder| {
                let files = attach::newest(&folder);
                (folder, files)
            });
            read.collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            if let Ok(files) = work.await {
                this.update(cx, |this, cx| {
                    this.recent_files = Some(files);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn close_menu(&mut self) {
        (self.menu, self.menu_waits) = (None, None);
        (self.over_button, self.over_menu) = (None, false);
        self.menu_held = false;
    }

    pub fn menu(&self) -> Option<Menu> {
        self.menu
    }

    pub fn folder_choices(&self) -> &[(String, Vec<PathBuf>)] {
        &self.folder_choices
    }

    pub fn recent_files(&self) -> Option<&Vec<Listed>> {
        self.recent_files.as_ref()
    }

    pub fn choose_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.close_menu();
        self.set_folder(folder, cx);
    }

    pub fn is_picked(&self, file: &Path) -> bool {
        let kept = self.picked.get(file).map_or(file, |kept| kept);
        self.attached.iter().any(|attached| attached == kept)
    }

    pub fn toggle_file(&mut self, file: PathBuf, cx: &mut Context<Self>) {
        if self.is_picked(&file) {
            let kept = self.picked.remove(&file).unwrap_or(file);
            self.detach(&kept, cx);
            return;
        }
        let kept = attach::keep(self.backend.store.root(), &file);
        if let Ok(kept) = &kept {
            self.picked.insert(file, kept.clone());
        }
        self.attach(kept, cx);
    }

    /// What the chat on the screen is written with.
    pub fn picks(&self) -> Picks {
        self.picks_of(self.selected.as_deref())
    }

    fn picks_of(&self, job: Option<&str>) -> Picks {
        let usual = &self.settings.picks;
        match job.and_then(|id| self.job(id)) {
            Some(job) => job.picks.clone().unwrap_or_else(|| Picks::of(job, usual)),
            None => self.new_picks.as_ref().unwrap_or(usual).clone(),
        }
    }

    /// A chat keeps its own picks; those of a new chat are also where the next one starts.
    fn keep_picks(&mut self, picks: Picks, cx: &mut Context<Self>) {
        if let Some(id) = self.selected.clone().filter(|id| self.job(id).is_some()) {
            let picks = picks.filled(&self.settings.picks);
            if let Some(job) = self.job_mut(&id) {
                job.picks = Some(picks);
            }
            self.save_job(&id, cx);
        } else {
            if let Some(half) = self.other.as_mut().filter(|half| half.selected.is_none()) {
                let usual = &self.settings.picks;
                half.new_picks.get_or_insert_with(|| usual.clone());
            }
            self.new_picks = Some(picks.clone());
            self.settings.picks = picks;
            self.save_settings(cx);
        }
        cx.notify();
    }

    fn put_model(&self, picks: &mut Picks, provider: Provider, id: String) {
        let wanted = self.engine_in(picks, provider).effort;
        let effort = self.known_model(provider, &id);
        let effort = effort.and_then(|model| model.effort(&wanted).cloned());
        let id = effort.map_or(id, |effort| effort.model);
        match id.is_empty() {
            true => drop(picks.models.remove(&provider)),
            false => drop(picks.models.insert(provider, id)),
        }
    }

    fn put_effort(&self, picks: &mut Picks, provider: Provider, level: String) {
        let model = self.known_model(provider, &picks.model(provider));
        let effort = model.and_then(|model| model.effort(&level).cloned());
        if let Some(effort) = effort {
            picks.models.insert(provider, effort.model);
        }
        picks.efforts.insert(provider, level);
    }

    pub fn set_model(&mut self, provider: Provider, id: String, cx: &mut Context<Self>) {
        let mut picks = self.picks();
        self.put_model(&mut picks, provider, id);
        self.keep_picks(picks, cx);
    }

    pub fn set_effort(&mut self, provider: Provider, level: String, cx: &mut Context<Self>) {
        let mut picks = self.picks();
        self.put_effort(&mut picks, provider, level);
        self.keep_picks(picks, cx);
    }

    /// Chooses what new chats start with.
    fn set_usual(
        &mut self,
        provider: Provider,
        put: impl FnOnce(&Self, &mut Picks),
        cx: &mut Context<Self>,
    ) {
        let mut picks = self.settings.picks.clone();
        put(self, &mut picks);
        self.settings.picks = picks;
        self.new_picks = None;
        if let Some(half) = &mut self.other {
            half.new_picks = None;
        }
        self.save_settings(cx);
        let engine = self.engine_in(&self.settings.picks, provider);
        if let Some((page, _)) = &self.settings_page {
            page.update(cx, |page, cx| page.set_engine(provider, engine, cx));
        }
        cx.notify();
    }

    fn known_model(&self, provider: Provider, id: &str) -> Option<&Model> {
        let models = self.models.get(&provider)?.as_ref().ok()?;
        models.iter().find(|model| model.is(id))
    }

    fn engine(&self, provider: Provider) -> Engine {
        self.engine_in(&self.picks(), provider)
    }

    fn engine_in(&self, picks: &Picks, provider: Provider) -> Engine {
        let model = picks.model(provider);
        let wanted = picks.effort(provider);
        let effort = match self.known_model(provider, &model) {
            // Gemini says the level in the name of the model.
            Some(known) if provider == Provider::Gemini => {
                let on = known.efforts.iter().find(|effort| effort.model == model);
                on.map(|on| on.level.clone()).unwrap_or_default()
            }
            Some(known) => {
                let on = known.effort(&wanted);
                on.map(|on| on.level.clone()).unwrap_or_default()
            }
            None => wanted,
        };
        let fast = self.known_model(provider, &model);
        let fast = fast.filter(|_| picks.fast);
        let fast = fast.and_then(|known| known.fast.clone());
        Engine {
            model,
            effort,
            fast,
        }
    }

    fn read_limits(&mut self, apart: u64, cx: &mut Context<Self>) {
        if now_millis() < self.limits_read_at.saturating_add(apart) {
            return;
        }
        self.limits_read_at = now_millis();
        for provider in Provider::ALL.into_iter().filter(|p| self.has_agent(*p)) {
            let agents = self.backend.agents.clone();
            let work = self
                .backend
                .runtime
                .spawn(async move { limits::read(&agents, provider).await });
            cx.spawn(async move |this, cx| {
                let limits = work.await.map_err(Into::into).flatten();
                let limits = limits.map_err(|error: anyhow::Error| format!("{error:#}"));
                this.update(cx, |this, cx| {
                    this.limits.insert(provider, limits);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    pub fn watch(&mut self, cx: &mut Context<Self>) {
        let root = self.backend.store.root().to_path_buf();
        let watches = watch::all(&root);
        for watch in &watches {
            let job = self.job(&watch.job);
            if job.is_none() && self.backend.store.has_job(&watch.job) {
                continue;
            }
            let job = job.filter(|j| j.trashed_at.is_none());
            let Some(busy) = job.map(Job::is_running) else {
                watch::end(&root, &watch.id);
                continue;
            };
            if self.looking_at.contains(&watch.id) {
                continue;
            }
            let mut watch = watch.clone();
            if watch.found.is_some() {
                if !busy {
                    self.wake_agent(watch, cx);
                }
            } else if watch.started {
                watch.found = Some(to_model::WATCH_BROKEN_OFF.into());
                self.keep_watch(&watch, cx);
            } else if watch.due <= now_millis() {
                self.look_at(watch, cx);
            }
        }
        if let Some(text) = self.follow.take_due() {
            self.notify_user(None, &text, cx);
            self.start_waving(cx);
            self.save_follow(cx);
            cx.notify();
        }
        if self.watches != watches {
            self.watches = watches;
            cx.notify();
        }
    }

    fn look_at(&mut self, mut watch: Watch, cx: &mut Context<Self>) {
        if watch.command.is_none() {
            watch.found = Some(String::new());
            self.keep_watch(&watch, cx);
            return;
        }
        watch.started = watch.is_background();
        self.keep_watch(&watch, cx);
        self.looking_at.insert(watch.id.clone());
        let id = watch.id.clone();
        let work = self.backend.runtime.spawn(async move {
            let (code, output) = watch.look().await;
            watch.looked(code, output);
            watch
        });
        cx.spawn(async move |this, cx| {
            let watch = work.await;
            this.update(cx, |this, cx| {
                this.looking_at.remove(&id);
                if let Ok(watch) = watch {
                    this.keep_watch(&watch, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn wake_agent(&mut self, mut watch: Watch, cx: &mut Context<Self>) {
        let output = watch.found.take().unwrap_or_default();
        let goes_on = watch.goes_on();
        // Saved first so that the agent is not woken twice.
        match goes_on {
            true => self.keep_watch(&watch, cx),
            false => watch::end(self.backend.store.root(), &watch.id),
        }
        let (prompt, label) = match watch.limit {
            true => (
                to_model::LIMIT_STARTED_OVER.to_string(),
                to_user::LIMIT_STARTED_OVER.to_string(),
            ),
            false => (
                to_model::watch_found(&watch.reason, &output, goes_on),
                to_user::watch_woke(&watch.reason),
            ),
        };
        let step = Step {
            tool: Some(Tool::Other),
            detail: watch.command.unwrap_or_default(),
            output,
            ..Step::said(0, label.clone())
        };
        let (job, agent) = (watch.job, watch.agent);
        if !self.go_on(&job, Some(agent), vec![step], prompt.clone(), cx) {
            self.ask(Some(job), prompt, Some(label), vec![agent], cx);
        }
    }

    fn resume_at_reset(&mut self, job: &str, agent: Provider, resets: u64, cx: &mut Context<Self>) {
        let watch = Watch::for_limit(job, agent, to_user::GOES_ON_AT_RESET, resets);
        self.watches.retain(|kept| kept.id != watch.id);
        match watch.add(self.backend.store.root()) {
            Ok(()) => self.watches.push(watch),
            Err(error) => self.show_notice(format!("{error:#}"), cx),
        }
        cx.notify();
    }

    fn look_up_reset(&mut self, key: &AnswerKey, agent: Provider, cx: &mut Context<Self>) {
        let (agents, key) = (self.backend.agents.clone(), key.clone());
        let work = self.backend.runtime.spawn(async move {
            let limits = limits::read(&agents, agent).await.ok()?;
            limits::starts_over(&limits)
        });
        cx.spawn(async move |this, cx| {
            let Ok(Some(resets)) = work.await else {
                return;
            };
            this.update(cx, |this, cx| {
                let last = this.job(&key.0).is_some_and(|j| j.turns.len() == key.1 + 1);
                let failed = this.answer_mut(&key).map(|a| a.status) == Some(AnswerStatus::Failed);
                if last && failed && this.settings.go_on_at_reset {
                    this.resume_at_reset(&key.0, agent, resets, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn cancel_limit_watches(&mut self, over: impl Fn(&Watch) -> bool) {
        let root = self.backend.store.root();
        self.watches.retain(|watch| {
            let ends = watch.limit && over(watch);
            if ends {
                watch::end(root, &watch.id);
            }
            !ends
        });
    }

    fn keep_watch(&mut self, watch: &Watch, cx: &mut Context<Self>) {
        if let Err(error) = watch.update(self.backend.store.root()) {
            self.show_notice(format!("{error:#}"), cx);
        }
    }

    pub fn stop_watching(&mut self, id: &str, cx: &mut Context<Self>) {
        watch::end(self.backend.store.root(), id);
        let ended = self.watches.iter().position(|watch| watch.id == id);
        if let Some(watch) = ended.map(|ix| self.watches.remove(ix)) {
            if !watch.limit
                && let Some(job) = self.job_mut(&watch.job)
            {
                let line = to_model::watch_closed_by_user(&watch.reason);
                job.untold.push(line);
            }
            self.save_job(&watch.job, cx);
        }
        cx.notify();
    }

    fn detach(&mut self, file: &std::path::Path, cx: &mut Context<Self>) {
        self.attached.retain(|kept| kept != file);
        cx.notify();
    }

    fn pick_files(&mut self, cx: &mut Context<Self>) {
        self.close_menu();
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(to_user::ATTACH.into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                this.update(cx, |this, cx| this.take_in(&paths, cx)).ok();
            }
        })
        .detach();
    }

    fn pick_folder(&mut self, cx: &mut Context<Self>) {
        self.close_menu();
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(to_user::PICK.into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                this.update(cx, |this, cx| this.set_folder(path, cx)).ok();
            }
        })
        .detach();
    }

    fn folder_of(&self, job: &Job) -> PathBuf {
        let own = || self.backend.store.root().join("calisma");
        job.folder.clone().unwrap_or_else(own)
    }

    pub fn open_link(&mut self, link: &str, id: Option<&str>, cx: &mut Context<Self>) {
        let folder = match id.and_then(|id| self.job(id)) {
            Some(job) => self.folder_of(job),
            None => self.backend.store.root().to_path_buf(),
        };
        let path = match link::target(link, &folder) {
            Target::Web => return cx.open_url(link),
            Target::Missing(path) => {
                let path = path.display().to_string();
                return self.show_notice(to_user::no_such_file(&path), cx);
            }
            Target::File(path) => path,
        };
        let work = self.backend.runtime.spawn(link::open(path.clone()));
        cx.spawn(async move |this, cx| {
            if !work.await.unwrap_or(false) {
                let path = path.display().to_string();
                this.update(cx, |this, cx| {
                    this.show_notice(to_user::could_not_open(&path), cx)
                })
                .ok();
            }
        })
        .detach();
    }

    fn show_notice(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.notice = Some(text.into());
        cx.notify();
    }

    fn save_job(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(Err(error)) = self.job(id).map(|job| self.backend.store.save_job(job)) {
            self.show_notice(to_user::job_not_saved(&error), cx);
        }
        if self.follow.drop_stale(&self.jobs) {
            self.save_follow(cx);
            cx.notify();
        }
    }

    fn save_settings(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = self.backend.store.save_settings(&self.settings) {
            self.show_notice(to_user::settings_not_saved(&error), cx);
        }
    }

    fn mark_seen(&mut self, cx: &mut Context<Self>) {
        if !self.window_active || self.page_is_open() {
            return;
        }
        let shown: Vec<String> = self.shown().into_iter().map(String::from).collect();
        for id in shown {
            if self.job(&id).is_some_and(|j| j.unread && !j.is_running()) {
                if let Some(job) = self.job_mut(&id) {
                    job.unread = false;
                }
                self.save_job(&id, cx);
                cx.notify();
            }
        }
    }

    pub fn select(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = &id {
            self.turn_to_half_of(id, cx);
        }
        self.stash_draft(cx);
        self.searching = false;
        self.navigating = false;
        self.held = None;
        (self.new_in, self.crew) = (None, None);
        self.stage = None;
        (self.whole_prompt, self.shown_note) = (false, None);
        self.talk_open = false;
        (self.writes_to, self.answers_post) = (None, None);
        self.desk_tab.take();
        if id.as_deref().is_some_and(|id| !self.fetch_archived(id, cx)) {
            return;
        }
        if let Some(id) = id.as_deref().filter(|_| !self.show_trash) {
            self.show_place(id, cx);
        }
        if let Some(id) = &id {
            self.has_looked(id);
        }
        self.selected = id;
        if self.new_draft.is_empty() {
            self.new_picks = None;
            self.start_in_area();
        }
        (self.settings_page, self.notes_page) = (None, None);
        self.show_latest();
        self.mark_seen(cx);
        let draft = match self.selected_job() {
            Some(job) => job.draft.clone(),
            None => self.new_draft.clone(),
        };
        let (text, files) = attach::split(&draft);
        let text = text.to_string();
        self.attached = files;
        self.composer.update(cx, |state, cx| {
            state.set_value(text, window, cx);
            state.focus(window, cx)
        });
        cx.notify();
    }

    /// Reads the whole chat if only its name is known; false if that is not possible.
    fn fetch_archived(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let Some(stub) = self.job(id).filter(|j| j.archived) else {
            return true;
        };
        match self.backend.store.archived_job(&stub.id) {
            Ok(whole) => {
                if let Some(job) = self.job_mut(&whole.id) {
                    let trashed_at = job.trashed_at;
                    *job = Job {
                        trashed_at,
                        ..whole
                    };
                }
                true
            }
            Err(error) => {
                self.show_notice(to_user::old_job_not_opened(&error), cx);
                false
            }
        }
    }

    fn show_latest(&mut self) {
        let other = self
            .other
            .is_some()
            .then(|| self.shown().pop().map(String::from));
        let other = other
            .flatten()
            .filter(|id| self.selected.as_ref() != Some(id));
        self.places.retain(|key, _| other.as_ref() == Some(&key.0));
        self.viewing = None;
        self.open_card = None;
        self.previous_card = None;
    }

    fn typed(&self, cx: &App) -> String {
        attach::join(self.composer.read(cx).value().trim(), &self.attached)
    }

    fn stash_draft(&mut self, cx: &mut Context<Self>) {
        let text = self.typed(cx);
        self.set_draft(text, cx);
    }

    fn set_draft(&mut self, text: String, cx: &mut Context<Self>) {
        let Some(id) = self.selected.clone().filter(|id| self.job(id).is_some()) else {
            self.new_draft = text;
            return;
        };
        if let Some(job) = self.job_mut(&id).filter(|j| j.draft != text) {
            job.draft = text;
            self.save_job(&id, cx);
        }
    }

    pub fn defer_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.typed(cx);
        if text.is_empty() {
            return;
        }
        if self.selected_job().is_some_and(Job::is_parked) {
            self.select(None, window, cx);
            return;
        }
        let mut job = Job::new(&text);
        job.draft = text;
        job.folder = self.folder().cloned();
        job.picks = Some(self.picks());
        let id = job.id.clone();
        self.jobs.insert(0, job);
        self.save_job(&id, cx);
        self.add_to_shelf(&id, cx);
        self.attached.clear();
        self.set_draft(String::new(), cx);
        self.composer
            .update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }

    pub fn trash(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.job(id).is_some_and(Job::is_running) {
            self.show_notice(to_user::STILL_RUNNING, cx);
            return;
        }
        if self.selected.as_deref() == Some(id) {
            self.select(None, window, cx);
        } else if self.is_shown(id) {
            self.in_other(|this| this.select(None, window, cx));
            self.refocus = true;
        }
        self.set_trashed(id, Some(now_millis()), cx);
    }

    pub fn restore(&mut self, id: &str, cx: &mut Context<Self>) {
        self.set_trashed(id, None, cx);
        self.settle(id, cx);
    }

    fn restore_if_trashed(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.job(id).is_some_and(|j| j.trashed_at.is_some()) {
            self.restore(id, cx);
        }
    }

    fn set_trashed(&mut self, id: &str, at: Option<u64>, cx: &mut Context<Self>) {
        if self.job(id).is_some_and(|j| j.archived) {
            match self.backend.store.archived_job(id) {
                Ok(whole) => {
                    if let Some(job) = self.job_mut(id) {
                        *job = whole;
                    }
                }
                Err(error) => {
                    self.show_notice(to_user::old_job_not_opened(&error), cx);
                    return;
                }
            }
        }
        if let Some(job) = self.job_mut(id) {
            job.trashed_at = at;
        }
        self.save_job(id, cx);
        cx.notify();
    }

    fn restore_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let last = self.jobs.iter().filter(|j| j.trashed_at.is_some());
        let Some(id) = last.max_by_key(|j| j.trashed_at).map(|j| j.id.clone()) else {
            return;
        };
        self.restore(&id, cx);
        self.select(Some(id), window, cx);
    }

    fn modifiers_changed(&mut self, modifiers: Modifiers, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.modifiers, modifiers);
        if modifiers == Modifiers::none() {
            return;
        }
        let tap = modifiers == Modifiers::command() && before == Modifiers::none();
        let last = self.tapped.take();
        if !tap {
            return;
        }
        if last.is_some_and(|at| at.elapsed() < DOUBLE_TAP) {
            self.show_keys = !self.show_keys;
            cx.notify();
        } else {
            self.tapped = Some(Instant::now());
        }
    }

    fn focused_answer(&self) -> Option<(AnswerKey, &Answer)> {
        let (turn, job) = (self.viewed_turn()?, self.selected_job()?);
        let answers = &job.turns[turn].answers;
        let ix = match self.open_card.filter(|ix| *ix < answers.len()) {
            Some(ix) => ix,
            None => answers.iter().position(Answer::is_shareable)?,
        };
        Some(((job.id.clone(), turn, ix), &answers[ix]))
    }

    fn can_ask(&self) -> bool {
        self.selected_job().is_some_and(|job| {
            !job.is_running() && self.viewed_turn().is_some_and(|t| t + 1 == job.turns.len())
        })
    }

    fn save_focused(&mut self, cx: &mut Context<Self>) {
        let ready = self.focused_answer();
        if let Some((key, _)) = ready.filter(|(_, a)| a.is_shareable() && !a.saved) {
            self.save_to_beyin(key, cx);
        }
    }

    fn copy_focused(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.focused_answer().map(|(_, a)| a.words()) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.show_notice(to_user::COPIED, cx);
        }
    }

    fn check_focused(&mut self, checker: Provider, cx: &mut Context<Self>) {
        let ready = self.focused_answer().filter(|_| self.can_ask());
        let author = ready
            .filter(|(_, a)| a.is_shareable())
            .map(|(_, a)| a.provider);
        if let Some(author) = author.filter(|author| *author != checker) {
            self.ask_to_check(author, checker, cx);
        }
    }

    fn merge_focused(&mut self, cx: &mut Context<Self>) {
        let Some((key, answer)) = self.focused_answer().filter(|_| self.can_ask()) else {
            return;
        };
        let by = answer.provider;
        let turn = self.job(&key.0).map(|j| &j.turns[key.1]);
        let answers = turn.into_iter().flat_map(|t| &t.answers);
        let authors: Vec<_> = answers
            .filter(|a| a.is_shareable())
            .map(|a| a.provider)
            .collect();
        if authors.len() > 1 {
            self.merge(&authors, by, cx);
        }
    }

    fn retry_failed(&mut self, cx: &mut Context<Self>) {
        let (Some(id), Some(turn), true) =
            (self.selected.clone(), self.viewed_turn(), self.can_ask())
        else {
            return;
        };
        let answers = self.job(&id).map_or(&[][..], |j| &j.turns[turn].answers);
        let failed: Vec<_> = (0..answers.len())
            .filter(|ix| answers[*ix].status != AnswerStatus::Done)
            .collect();
        for ix in failed {
            self.retry((id.clone(), turn, ix), cx);
        }
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.menu, Some(Menu::Engine | Menu::Limits)) {
            self.escaped = Some(Instant::now());
            self.close_menu();
            cx.notify();
            return;
        }
        if self.reply_box.focus_handle(cx).is_focused(window) {
            self.dismiss_toast(window, cx);
            return;
        }
        // Ignore key repeat: one press must not both close a panel and stop the agent.
        let held = self.escaped.replace(Instant::now());
        let held = held.is_some_and(|at| at.elapsed() < HELD);
        if self.show_keys || self.stage.is_some() {
            self.show_keys = false;
            self.stage = None;
            cx.notify();
        } else if self.naming.is_some() {
            self.finish_naming(false, cx);
            self.enter_list(window, cx);
        } else if self.held.take().is_some() {
            cx.notify();
        } else if self.searching {
            self.leave_search(window, cx);
        } else if self.navigating {
            self.close_list(window, cx);
        } else if self.page_is_open() {
            self.close_page(window, cx);
        } else if !held && self.question().is_some() {
            self.answer_question(false, cx);
        } else if !held && self.selected_job().is_some_and(Job::is_running) {
            self.stop("Esc", cx);
        } else if !held && self.selected.is_none() && self.is_talking() {
            self.stop_talking(cx);
        }
    }

    pub fn viewed_turn(&self) -> Option<usize> {
        let last = self.selected_job()?.turns.len().checked_sub(1)?;
        Some(self.viewing.unwrap_or(last).min(last))
    }

    fn view_turn(&mut self, turn: usize, cx: &mut Context<Self>) {
        let count = self.selected_job().map_or(0, |j| j.turns.len());
        self.show_latest();
        self.viewing = (turn + 1 < count).then_some(turn);
        cx.notify();
    }

    fn step_turn(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(turn) = self.viewed_turn() {
            self.view_turn(turn.saturating_add_signed(by), cx);
        }
    }

    fn arrows_are_free(&self, cx: &App) -> bool {
        !self.searching
            && !self.page_is_open()
            && self.composer.read(cx).value().is_empty()
            && self.reply_box.read(cx).value().is_empty()
            && (self.selected.is_some() || self.talk_box.read(cx).value().is_empty())
    }

    fn arrow_turn(&mut self, by: isize, cx: &mut Context<Self>) {
        match self.arrows_are_free(cx) {
            true => self.step_turn(by, cx),
            false => cx.propagate(),
        }
    }

    fn arrow_job(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        match self.arrows_are_free(cx) {
            true => self.step(by, window, cx),
            false => cx.propagate(),
        }
    }

    pub fn start_helper(&mut self, cx: &mut Context<Self>) {
        let drawing = self.backend.runtime.spawn_blocking(mascot::still);
        cx.spawn(async move |this, cx| {
            if let Ok(image) = drawing.await {
                this.update(cx, |this, cx| {
                    this.still = Some(image);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        let runtime = self.backend.runtime.clone();
        // Sequential to limit CPU load.
        cx.spawn(async move |this, cx| {
            for mood in Mood::ALL {
                let drawing = runtime.spawn_blocking(move || mascot::animate(mood));
                let Ok(image) = drawing.await else {
                    continue;
                };
                let kept = this.update(cx, |this, cx| {
                    this.moods.insert(mood, image);
                    cx.notify();
                });
                if kept.is_err() {
                    return;
                }
            }
        })
        .detach();
        self.check_alarms(cx);
        self.read_limits(0, cx);
        self.read_models(cx);
        cx.spawn(async move |this, cx| {
            loop {
                let busy = this.update(cx, |this, cx| {
                    this.watch(cx);
                    this.tend_swarms(cx)
                });
                let Ok(busy) = busy else {
                    return;
                };
                let wait = if busy { TEND } else { WATCH };
                cx.background_executor().timer(wait).await;
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(CHECK).await;
                let alive = this.update(cx, |this, cx| {
                    this.check_alarms(cx);
                    let busy = this.jobs.iter().any(Job::is_running);
                    if !busy && this.follow.may_ask(&this.jobs) {
                        this.look_around(false, cx);
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    fn check_alarms(&mut self, cx: &mut Context<Self>) {
        let root = self.backend.store.root().to_path_buf();
        let work = self
            .backend
            .runtime
            .spawn(async move { alarm::ringing(&root).await });
        cx.spawn(async move |this, cx| {
            let ringing = work.await.map_err(Into::into).flatten();
            this.update(cx, |this, cx| {
                match ringing {
                    Ok(None) => return,
                    Ok(Some(alarms)) => {
                        this.alarms_missed = 0;
                        this.alarms = alarms.clone();
                        if let Some(text) = this.follow.hear(&alarms) {
                            this.notify_user(None, &text, cx);
                            this.start_waving(cx);
                        }
                    }
                    Err(_) => this.alarms_missed += 1,
                }
                this.save_follow(cx);
                this.explain_alarms(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn explain_alarms(&mut self, cx: &mut Context<Self>) {
        let Some(provider) = self.helper_agent().filter(|_| !self.looking) else {
            return;
        };
        let Some(brief) = self.follow.alarm_brief() else {
            return;
        };
        self.looking = true;
        self.save_follow(cx);
        let agents = self.backend.agents.clone();
        let engine = self.engine_in(&self.settings.picks, provider);
        let look = follow::look(agents, provider, engine, brief);
        let work = self.backend.runtime.spawn(look);
        cx.spawn(async move |this, cx| {
            let found = work.await.map_err(Into::into).flatten();
            this.update(cx, |this, cx| {
                this.looking = false;
                if let Ok(Some(found)) = found {
                    this.notify_user(None, &found.text, cx);
                    this.start_waving(cx);
                    this.follow.explain(found);
                    this.save_follow(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn helper_agent(&self) -> Option<Provider> {
        Provider::ALL.into_iter().find(|p| self.has_agent(*p))
    }

    fn mood(&self) -> Mood {
        if self.happy.is_some() {
            Mood::Happy
        } else if self.waving.is_some() {
            Mood::Asking
        } else if self.looking || self.jobs.iter().any(Job::is_running) {
            Mood::Thinking
        } else {
            Mood::Idle
        }
    }

    fn has_question(&self) -> bool {
        self.follow.current().is_some() || self.jobs.iter().any(|j| j.asking)
    }

    fn start_waving(&mut self, cx: &mut Context<Self>) {
        self.waving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CHEER).await;
            this.update(cx, |this, cx| {
                this.waving = None;
                cx.notify();
            })
            .ok();
        }));
    }

    fn show_happy(&mut self, cx: &mut Context<Self>) {
        self.happy = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CHEER).await;
            this.update(cx, |this, cx| {
                this.happy = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn ask_helper(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_to(false, cx);
        self.select(None, window, cx);
        self.talk_open = true;
        self.talk_box
            .update(cx, |state, cx| state.focus(window, cx));
    }

    fn look_around(&mut self, asked_by_user: bool, cx: &mut Context<Self>) {
        let Some(provider) = self.helper_agent() else {
            return;
        };
        if self.looking {
            return;
        }
        self.looking = true;
        self.follow.asked();
        self.save_follow(cx);
        let seen = now_millis();
        let (follow, jobs) = (self.follow.clone(), self.jobs.clone());
        let (store, agents) = (self.backend.store.clone(), self.backend.agents.clone());
        let engine = self.engine_in(&self.settings.picks, provider);
        let work = self.backend.runtime.spawn(async move {
            let brief = tokio::task::spawn_blocking(move || follow.brief(&jobs, &store)).await?;
            follow::look(agents, provider, engine, brief).await
        });
        cx.spawn(async move |this, cx| {
            let found = work.await.map_err(Into::into).flatten();
            this.update(cx, |this, cx| {
                this.looking = false;
                let found = found.map(|found| {
                    let mut reminder = found?;
                    reminder.seen = seen;
                    (!reminder.is_stale(&this.jobs)).then_some(reminder)
                });
                match found {
                    Ok(Some(reminder)) => {
                        this.notify_user(None, &reminder.text, cx);
                        this.start_waving(cx);
                        this.follow.add(reminder);
                        this.save_follow(cx);
                    }
                    Ok(None) if asked_by_user => this.helper_says(to_user::NOTHING_FORGOTTEN, cx),
                    Err(error) if asked_by_user => {
                        this.show_notice(to_user::could_not_look(&error), cx)
                    }
                    _ => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn save_follow(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = self.follow.save(self.backend.store.root()) {
            self.show_notice(format!("{error:#}"), cx);
        }
    }

    pub fn follow_mut(&mut self) -> &mut Follow {
        &mut self.follow
    }

    pub fn choose(&mut self, choice: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(reminder) = self.follow.current().cloned() else {
            return;
        };
        let Some(choice) = reminder.choices.get(choice) else {
            return;
        };
        let job = reminder.job.clone().filter(|id| self.job(id).is_some());
        self.select(job, window, cx);
        let prompt = [&choice.prompt, to_model::CONTEXT, &reminder.text].concat();
        if self.start_with_one(prompt, choice.label.clone(), choice.folder.clone(), cx) {
            if self.follow.current() == Some(&reminder) {
                self.follow.take();
            }
            self.save_follow(cx);
            self.show_happy(cx);
        }
    }

    fn put_off(&mut self, for_good: bool, cx: &mut Context<Self>) {
        if self.selected.is_some() || self.follow.current().is_none() {
            return;
        }
        match for_good {
            true => self.follow.settle(to_model::NOT_WANTED),
            false => self.follow.snooze(),
        }
        self.save_follow(cx);
        cx.notify();
    }

    fn notify_user(&self, job: Option<&str>, text: &str, cx: &App) {
        if self.window_active {
            return;
        }
        cx.show_system_notification(SystemNotification {
            tag: job.unwrap_or(HELPER).to_string().into(),
            title: to_user::APP.into(),
            body: text.to_string().into(),
            actions: Vec::new(),
        });
    }

    pub fn listen_for_clicks(&self, window: &Window, cx: &mut Context<Self>) {
        let (handle, this) = (window.window_handle(), cx.entity().downgrade());
        cx.on_system_notification_response(move |response, cx| {
            cx.activate(true);
            let opened = handle.update(cx, |_, window, cx| {
                window.activate_window();
                this.update(cx, |this, cx| {
                    let job = this.job(&response.tag).map(|j| j.id.clone());
                    this.select(job, window, cx)
                })
            });
            opened.ok();
        });
    }

    fn pick(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        match self.selected {
            Some(_) => self.toggle_card(ix, cx),
            None => self.choose(ix, window, cx),
        }
    }

    fn toggle_card(&mut self, card: usize, cx: &mut Context<Self>) {
        let count = self
            .viewed_turn()
            .and_then(|turn| Some(self.selected_job()?.turns[turn].answers.len()));
        if count.is_none_or(|count| count < 2 || card >= count) {
            return;
        }
        self.previous_card = self.open_card;
        self.open_card = (self.open_card != Some(card)).then_some(card);
        cx.notify();
    }

    fn next_waiting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = self
            .jobs
            .iter()
            .find(|j| j.waiting().is_some() && Some(&j.id) != self.selected.as_ref())
            .map(|j| j.id.clone());
        if next.is_some() {
            self.select(next, window, cx);
        }
    }

    fn step(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let places = self.shelf.places();
        let here = |job: &&Job| places.of(job).is_some_and(|spot| spot.0 == self.shelf.area);
        let order: Vec<String> = view::rail_order(&self.jobs, "", false)
            .into_iter()
            .filter(here)
            .map(|j| j.id.clone())
            .collect();
        if order.is_empty() {
            return;
        }
        let current = order
            .iter()
            .position(|id| Some(id) == self.selected.as_ref());
        let next = match current {
            Some(ix) => (ix as isize - by).clamp(0, order.len() as isize - 1) as usize,
            None => 0,
        };
        self.select(Some(order[next].clone()), window, cx);
    }

    pub fn toggle_target(&mut self, provider: Provider, cx: &mut Context<Self>) {
        let mut picks = self.picks();
        let targets = &mut picks.targets;
        match targets.iter().position(|p| *p == provider) {
            _ if targets.len() < 2 => *targets = vec![provider],
            Some(ix) => _ = targets.remove(ix),
            None => targets.push(provider),
        }
        self.picked(picks, cx);
    }

    fn picked(&mut self, picks: Picks, cx: &mut Context<Self>) {
        self.picked_in = self.selected.clone();
        self.keep_picks(picks, cx);
    }

    pub fn set_worker(&mut self, provider: Provider, cx: &mut Context<Self>) {
        let mut picks = self.picks();
        let targets = &mut picks.targets;
        match targets.iter().position(|p| *p == provider) {
            Some(ix) => targets.swap(0, ix),
            None if targets.is_empty() => targets.push(provider),
            None => targets[0] = provider,
        }
        self.picked(picks, cx);
    }

    pub fn toggle_second(&mut self, provider: Provider, cx: &mut Context<Self>) {
        let mut picks = self.picks();
        let targets = &mut picks.targets;
        match targets.iter().position(|p| *p == provider) {
            Some(ix) => _ = targets.remove(ix),
            None => targets.push(provider),
        }
        self.picked(picks, cx);
    }

    pub fn choose_way(&mut self, way: Way, cx: &mut Context<Self>) {
        let mut picks = self.picks();
        if way == Way::Alone {
            picks.targets.truncate(1);
            return self.picked(picks, cx);
        }
        if picks.targets.len() < 2 {
            let mut others = Provider::ALL.into_iter();
            let second = others.find(|p| !picks.targets.contains(p) && self.has_agent(*p));
            let Some(second) = second else {
                return self.show_notice(to_user::NO_SECOND, cx);
            };
            picks.targets.push(second);
        }
        picks.others_check = way == Way::Checked;
        self.picked(picks, cx);
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = self.typed(cx);
        if prompt.is_empty() {
            return;
        }
        let swarm = self.selected_job().filter(|job| job.swarm.is_some());
        let sent = match (swarm.map(|job| job.id.clone()), self.crew()) {
            (Some(id), _) => self.write_on_board(&id, prompt, cx),
            (None, Some(crew)) => self.start_swarm(prompt, crew, self.selected.clone(), cx),
            (None, None) => self.send(prompt, self.picks().targets, cx),
        };
        if sent {
            self.new_draft.clear();
            self.attached.clear();
            self.set_draft(String::new(), cx);
            self.composer
                .update(cx, |state, cx| state.set_value("", window, cx));
        }
    }

    pub fn send(&mut self, prompt: String, targets: Vec<Provider>, cx: &mut Context<Self>) -> bool {
        self.send_as(prompt, None, targets, cx)
    }

    fn send_as(
        &mut self,
        prompt: String,
        label: Option<String>,
        targets: Vec<Provider>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.hands_over(&targets) {
            return self.hand_over(prompt, label, targets, cx);
        }
        if self.selected_job().is_some_and(Job::is_running) {
            self.send_while_running(prompt, cx);
            return true;
        }
        self.ask(self.selected.clone(), prompt, label, targets, cx)
    }

    fn hands_over(&self, targets: &[Provider]) -> bool {
        let Some(job) = self.selected_job().filter(|job| job.is_running()) else {
            return false;
        };
        let answers = job.turns.iter().flat_map(|turn| &turn.answers);
        let mut working = answers.filter(|a| a.status == AnswerStatus::Running);
        self.picked_in.as_ref() == Some(&job.id)
            && !targets.is_empty()
            && working.all(|a| !targets.contains(&a.provider))
    }

    fn hand_over(
        &mut self,
        prompt: String,
        label: Option<String>,
        targets: Vec<Provider>,
        cx: &mut Context<Self>,
    ) -> bool {
        let job = self.selected.clone();
        if targets.iter().any(|agent| !self.has_agent(*agent)) {
            return self.ask(job, prompt, label, targets, cx);
        }
        let waiting = job.as_ref().and_then(|id| self.job_mut(id));
        let mut said = waiting.map_or_else(Vec::new, |job| std::mem::take(&mut job.queue));
        said.push(prompt);
        self.stop(to_user::HANDED_OVER, cx);
        self.ask(job, attach::merge(&said), label, targets, cx)
    }

    fn ask(
        &mut self,
        job: Option<String>,
        prompt: String,
        label: Option<String>,
        targets: Vec<Provider>,
        cx: &mut Context<Self>,
    ) -> bool {
        if targets.is_empty() {
            self.show_notice(to_user::PICK_WHO, cx);
            return false;
        }
        let missing: Vec<_> = targets
            .iter()
            .filter(|p| !self.has_agent(**p))
            .map(|p| p.name())
            .collect();
        if !missing.is_empty() {
            let text = to_user::ask_without(&missing.join(" ve "));
            self.show_notice(text, cx);
            return false;
        }
        self.notice = None;
        let job = job.filter(|id| self.job(id).is_some());
        let mut picks = self.picks_of(job.as_deref());
        if job.is_none() {
            picks.targets = targets.clone();
        }

        let answers = targets
            .iter()
            .enumerate()
            .map(|(ix, p)| Answer {
                // Agents share the folder; only the first may write.
                reads: ix > 0,
                checks: ix > 0 && picks.others_check,
                ..Answer::running(*p, self.engine_in(&picks, *p))
            })
            .collect();
        let labelled = label.is_some();
        let title = label.clone().unwrap_or_else(|| prompt.clone());
        let turn = Turn {
            prompt: prompt.clone(),
            label,
            notes: Vec::new(),
            answers,
        };
        let id = match job {
            Some(id) => id,
            None => {
                let mut job = Job::new(&title);
                job.folder = self.new_folder.clone();
                let id = job.id.clone();
                self.jobs.insert(0, job);
                self.add_to_shelf(&id, cx);
                (self.new_in, self.new_picks) = (None, None);
                self.show_place(&id, cx);
                self.has_looked(&id);
                self.selected = Some(id.clone());
                id
            }
        };
        self.restore_if_trashed(&id, cx);
        let Some(job) = self.job_mut(&id) else {
            return false;
        };
        if job.is_parked() {
            job.title = title_from(&title);
        }
        job.named |= labelled && job.turns.is_empty();
        job.picks.get_or_insert(picks);
        job.turns.push(turn);
        job.unread = false;
        job.updated_at = now_millis();
        let turn_ix = job.turns.len() - 1;
        self.jobs.sort_by_key(|j| std::cmp::Reverse(j.updated_at));
        self.save_job(&id, cx);
        if self.selected.as_ref() == Some(&id) {
            self.show_latest();
        }
        self.name_job(&id, cx);
        cx.notify();

        let Some(vault) = self.settings.vault.clone() else {
            self.start_turn(&id, turn_ix, cx);
            return true;
        };
        let notes = self
            .backend
            .runtime
            .spawn(async move { beyin::context(&vault, attach::split(&prompt).0).await });
        cx.spawn(async move |this, cx| {
            let notes = notes.await;
            this.update(cx, |this, cx| {
                let mut running = this.running.keys();
                if running.any(|key| key.0 == id && key.1 == turn_ix) {
                    return;
                }
                match notes {
                    Ok(Ok(notes)) => {
                        if let Some(job) = this.job_mut(&id) {
                            job.turns[turn_ix].notes = notes;
                        }
                    }
                    Ok(Err(error)) => this.show_notice(to_user::asked_without_notes(&error), cx),
                    Err(_) => this.show_notice(to_user::ASKED_WITHOUT_NOTES, cx),
                }
                this.start_turn(&id, turn_ix, cx);
            })
            .ok();
        })
        .detach();
        true
    }

    fn start_turn(&mut self, id: &str, turn_ix: usize, cx: &mut Context<Self>) {
        let count = self.job(id).map_or(0, |j| j.turns[turn_ix].answers.len());
        for answer_ix in 0..count {
            self.start_answer((id.to_string(), turn_ix, answer_ix), None, cx);
        }
    }

    fn start_answer(&mut self, key: AnswerKey, more: Option<String>, cx: &mut Context<Self>) {
        let Some(answer) = self
            .answer_mut(&key)
            .filter(|a| a.status == AnswerStatus::Running)
        else {
            return;
        };
        let (provider, model) = (answer.provider, answer.model.clone());
        let (effort, fast) = (answer.effort.clone(), answer.fast.clone());
        let alone = self.job(&key.0).is_some_and(|job| job.under.is_some());
        let answer_reads = alone && self.answer_mut(&key).is_some_and(|a| a.reads);
        let checked = self.checked_by(&key);
        let writer = self.writer_beside(&key).map(|a| a.provider);
        let only_reads = answer_reads || writer.is_some();
        if checked.is_some_and(|a| a.status == AnswerStatus::Running) {
            self.to_check.insert(key, more);
            return;
        }
        let checked = checked.map(|a| (a.provider, a.told()));
        let beside: Vec<_> = self
            .job(&key.0)
            .and_then(|job| job.turns.get(key.1))
            .map(|turn| turn.answers.iter().map(|a| a.provider).collect())
            .unwrap_or_default();
        self.cancel_limit_watches(|w| {
            w.job == key.0 && (w.agent == provider || !beside.contains(&w.agent))
        });
        let Some(answer) = self.answer_mut(&key) else {
            return;
        };
        let said = answer.steps.iter().filter(|step| step.tool.is_none());
        let said: Vec<_> = said.map(|step| step.what.clone()).collect();
        let Some(job) = self.job(&key.0) else {
            return;
        };
        let mut files = job.files(job.sessions.get(&provider).map_or(0, |s| s.turns));
        let prompt = match more {
            Some(more) => {
                files.extend(attach::split(&more).1);
                more
            }
            None => {
                files.extend(said.iter().flat_map(|text| attach::split(text).1));
                let said = said.iter().map(|text| to_model::said_meanwhile(text));
                job.news(provider) + &said.collect::<String>()
            }
        };
        let untold = job.untold.join("\n");
        let prompt = match untold.is_empty() {
            true => prompt,
            false => to_model::with_untold(&untold, &prompt),
        };
        let prompt = match (&checked, writer) {
            (Some((writer, told)), _) => to_model::checks(*writer, told, &prompt),
            (None, Some(writer)) => to_model::reads_beside(writer, &prompt),
            (None, None) => prompt,
        };
        let prompt = with_alarms(prompt, &alarm::known(self.backend.store.root()));
        let system = to_model::system(provider, self.settings.stop_disk_scans);
        let system = match alone {
            true => system,
            false => to_model::leading(&system),
        };
        let system = match crate::store::rules(self.backend.store.root()) {
            Some(rules) => to_model::with_rules(&rules, &system),
            None => system,
        };
        let manners = crate::store::manners(self.backend.store.root());
        let (system, prompt) = match manners.filter(|_| !alone) {
            Some(manners) => (
                to_model::with_manners(&manners, &system),
                to_model::reminded(&manners, &prompt),
            ),
            None => (system, prompt),
        };
        let request = Request {
            job: job.id.clone(),
            provider,
            model,
            effort,
            fast,
            session: job.sessions.get(&provider).map(|s| s.id.clone()),
            system,
            files,
            prompt,
            folder: self.folder_of(job),
            reads: only_reads,
            patience: self.settings.patience(),
            team: self.team_for(job),
        };
        let last = job
            .turns
            .get(key.1)
            .is_none_or(|t| key.2 + 1 >= t.answers.len());
        if last && let Some(job) = self.job_mut(&key.0) {
            job.untold.clear();
        }
        let (tx, rx) = async_channel::unbounded();
        let (say, asides) = async_channel::unbounded();
        let agents = self.backend.agents.clone();
        let task = self
            .backend
            .runtime
            .spawn(agents::run(agents, request, asides, tx));
        let run = task.id();
        let running = Running {
            task: task.abort_handle(),
            asides: say,
        };
        self.running.insert(key.clone(), running);
        if self.is_heard(&key.0) {
            let waiting = self.job(&key.0).map(|job| job.queue.clone());
            let running = &self.running[&key];
            for text in waiting.unwrap_or_default() {
                running.asides.try_send(text).ok();
            }
        }
        cx.spawn(async move |this, cx| {
            let mut finished = false;
            while let Ok(first) = rx.recv().await {
                let mut events = vec![first];
                while let Ok(next) = rx.try_recv() {
                    events.push(next);
                }
                finished |= events.iter().any(Event::is_last);
                if this
                    .update(cx, |this, cx| this.hear(&key, run, events, cx))
                    .is_err()
                {
                    return;
                }
            }
            if !finished {
                let lost = vec![Event::Failed(to_user::CONNECTION_LOST.into())];
                this.update(cx, |this, cx| this.hear(&key, run, lost, cx))
                    .ok();
            }
        })
        .detach();
    }

    fn writer_beside(&self, key: &AnswerKey) -> Option<&Answer> {
        let answers = &self.job(&key.0)?.turns.get(key.1)?.answers;
        answers.get(key.2).filter(|a| a.reads)?;
        answers.iter().find(|a| !a.reads)
    }

    fn checked_by(&self, key: &AnswerKey) -> Option<&Answer> {
        let answers = &self.job(&key.0)?.turns.get(key.1)?.answers;
        answers.get(key.2).filter(|a| a.checks)?;
        self.writer_beside(key)
    }

    fn let_check(&mut self, done: &AnswerKey, cx: &mut Context<Self>) {
        let Some(turn) = self.job(&done.0).and_then(|job| job.turns.get(done.1)) else {
            return;
        };
        let Some(answer) = turn.answers.get(done.2).filter(|a| !a.reads) else {
            return;
        };
        let ready = answer.status == AnswerStatus::Done && answer.asked().is_empty();
        for ix in 0..turn.answers.len() {
            let key = (done.0.clone(), done.1, ix);
            let held = self.to_check.remove(&key);
            let Some(answer) = self.answer_mut(&key) else {
                continue;
            };
            if held.is_none() && !answer.has_not_begun() {
                continue;
            }
            answer.status = match ready {
                true => AnswerStatus::Running,
                false => AnswerStatus::Stopped,
            };
            self.start_answer(key, held.flatten(), cx);
        }
    }

    /// Ignores events from a previous run of the same answer.
    fn hear(
        &mut self,
        key: &AnswerKey,
        run: tokio::task::Id,
        events: Vec<Event>,
        cx: &mut Context<Self>,
    ) {
        if self.running.get(key).is_some_and(|r| r.task.id() == run) {
            self.apply(key, events, cx);
        }
    }

    fn apply(&mut self, key: &AnswerKey, events: Vec<Event>, cx: &mut Context<Self>) {
        let Some(answer) = self
            .answer_mut(key)
            .filter(|a| a.status == AnswerStatus::Running)
        else {
            return;
        };
        let mut added = false;
        let mut heard = Vec::new();
        let mut refused = Vec::new();
        let (mut session, mut lost_session) = (None, false);
        let mut limited = None;
        for event in events {
            if !matches!(event, Event::Thought(_) | Event::Progress { .. }) {
                answer.end_thought();
            }
            match event {
                Event::Thought(text) => {
                    let before = answer.steps.len();
                    answer.think(&text);
                    added |= answer.steps.len() > before;
                }
                Event::Text(text) => {
                    answer.text.push_str(&text);
                    added = true;
                }
                Event::Step {
                    id,
                    tool,
                    what,
                    detail,
                }
                | Event::Draft {
                    id,
                    tool,
                    what,
                    detail,
                } => {
                    let at = answer.text.len();
                    answer.take_step(Step {
                        tool: Some(tool),
                        detail,
                        id,
                        running: true,
                        ..Step::said(at, what)
                    });
                    added = true;
                }
                Event::Progress { id, text } => {
                    let mut steps = answer.steps.iter_mut().rev();
                    if let Some(step) = steps.find(|s| s.running && s.id == id) {
                        step.output = text;
                    }
                }
                Event::Output { id, text, failed } => {
                    let mut steps = answer.steps.iter_mut().rev();
                    if let Some(step) = steps.find(|s| s.running && s.id == id) {
                        let text = match text.trim().is_empty() {
                            true => std::mem::take(&mut step.output),
                            false => text,
                        };
                        let sites = permits::refused_sites(&text).into_iter();
                        refused.extend(sites.map(|site| (site, step.what.clone())));
                        (step.output, step.failed, step.running) = (text, failed, false);
                    }
                }
                Event::Behind(id) => {
                    let mut steps = answer.steps.iter_mut().rev();
                    if let Some(step) = steps.find(|s| s.id == id) {
                        step.behind = true;
                    }
                }
                Event::Said(text) => {
                    answer
                        .steps
                        .push(Step::said(answer.text.len(), text.clone()));
                    heard.push(text);
                    added = true;
                }
                Event::Session(id) => session = Some(id),
                Event::Model(id) => answer.model = id,
                Event::Done => answer.status = AnswerStatus::Done,
                Event::Failed(error) => {
                    answer.status = AnswerStatus::Failed;
                    answer.error = Some(error);
                    lost_session = true;
                }
                Event::Limited { error, resets } => {
                    answer.status = AnswerStatus::Failed;
                    answer.error = Some(error);
                    limited = Some(resets);
                }
            }
        }
        let provider = answer.provider;
        let finished = answer.status != AnswerStatus::Running;
        if finished {
            answer
                .steps
                .iter_mut()
                .for_each(|step| step.running = false);
        }
        if let Some(job) = self.job_mut(&key.0) {
            if let Some(id) = session {
                let turns = key.1 + 1;
                job.sessions.insert(provider, Session { id, turns });
            }
            for text in heard {
                if let Some(ix) = job.queue.iter().position(|said| *said == text) {
                    job.queue.remove(ix);
                }
            }
            if lost_session {
                job.sessions.remove(&provider);
            }
        }
        for (site, reason) in refused {
            let agent = provider.name().to_string();
            self.note_refusal(&key.0, agent, reason, Permit::Site(site), cx);
        }
        if finished || added {
            self.rewrite(key, cx);
        }
        // A sub-agent reports its limit to the agent that started it.
        let reports = self.job(&key.0).map(|job| self.team_for(job)) == Some(agents::Team::Alone);
        match limited.filter(|_| self.settings.go_on_at_reset && !reports) {
            Some(Some(resets)) => self.resume_at_reset(&key.0, provider, resets, cx),
            Some(None) => self.look_up_reset(key, provider, cx),
            None => {}
        }
        if finished {
            self.finish(key, cx);
        }
        cx.notify();
    }

    fn finish(&mut self, key: &AnswerKey, cx: &mut Context<Self>) {
        self.running.remove(key);
        self.let_check(key, cx);
        if !self.job(&key.0).is_some_and(Job::is_running) {
            self.drop_questions(&key.0);
        }
        if self.limits_read_at > 0 {
            self.read_limits(LIMITS_APART, cx);
        }
        if self.send_queue(&key.0, cx) {
            return;
        }
        if self.job(&key.0).is_some_and(|job| job.under.is_some()) {
            self.save_job(&key.0, cx);
            return self.agent_rests(&key.0, cx);
        }
        if !self.job(&key.0).is_some_and(Job::is_running) {
            self.stop_under(&key.0, to_user::STOP, cx);
        }
        let rests = self.watches.iter().any(|w| w.limit && w.job == key.0);
        if let Some(job) = self.job_mut(&key.0).filter(|j| !j.is_running()) {
            job.updated_at = now_millis();
            let rests = rests && job.turns.last().is_some_and(|t| t.answers.len() == 1);
            job.unread = !rests;
            let text = match job.waiting() {
                _ if rests => to_user::job_rests(&job.title),
                Some(Waiting::Failed) => to_user::job_failed(&job.title),
                _ => to_user::job_finished(&job.title),
            };
            self.notify_user(Some(&key.0), &text, cx);
            self.add_toast(&key.0, cx);
            self.show_happy(cx);
        }
        self.save_job(&key.0, cx);
        self.name_job(&key.0, cx);
        if self.is_shown(&key.0) {
            self.mark_seen(cx);
        }
    }

    fn name_job(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(job) = self.job(id).filter(|job| !job.named && !job.archived) else {
            return;
        };
        let answers = job.turns.last().map(|turn| &turn.answers);
        let Some(provider) = answers.and_then(|a| a.first()).map(|a| a.provider) else {
            return;
        };
        if !self.has_agent(provider) || self.being_named.contains(id) {
            return;
        }
        let talk = follow::talk_to_name(job);
        let engine = match provider {
            Provider::Claude => Engine {
                model: "haiku".into(),
                ..Engine::default()
            },
            _ => self.engine_in(&self.picks_of(Some(id)), provider),
        };
        let agents = self.backend.agents.clone();
        let work = follow::name(agents, provider, engine, talk);
        let work = self.backend.runtime.spawn(work);
        let id = id.to_string();
        self.being_named.insert(id.clone());
        cx.spawn(async move |this, cx| {
            let name = work.await.map_err(Into::into).flatten();
            this.update(cx, |this, cx| {
                this.being_named.remove(&id);
                if let (Ok(Some(name)), Some(job)) = (name, this.job_mut(&id)) {
                    (job.title, job.named) = (name, true);
                    this.save_job(&id, cx);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn send_queue(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let Some(job) = self.job_mut(id).filter(|j| !j.is_running()) else {
            return false;
        };
        if job.queue.is_empty() {
            return false;
        }
        let said = std::mem::take(&mut job.queue);
        let steps = said.iter().map(|text| Step::said(0, text.clone()));
        self.go_on(id, None, steps.collect(), attach::merge(&said), cx)
    }

    fn go_on(
        &mut self,
        id: &str,
        agent: Option<Provider>,
        steps: Vec<Step>,
        prompt: String,
        cx: &mut Context<Self>,
    ) -> bool {
        self.restore_if_trashed(id, cx);
        let picks = self.picks_of(Some(id));
        let engines = Provider::ALL.map(|p| (p, self.engine_in(&picks, p)));
        let Some(job) = self.job_mut(id) else {
            return false;
        };
        let Some(turn_ix) = job.turns.len().checked_sub(1) else {
            return false;
        };
        let answers = job.turns[turn_ix].answers.iter_mut().enumerate();
        let mut going = Vec::new();
        for (ix, answer) in answers.filter(|(_, a)| agent.is_none_or(|p| p == a.provider)) {
            let key = (id.to_string(), turn_ix, ix);
            going.push((key, answer.provider, answer.told(), answer.cut_short()));
            if !answer.text.is_empty() {
                answer.text.push_str("\n\n");
            }
            let at = answer.text.len();
            let steps = steps.iter().map(|step| Step { at, ..step.clone() });
            answer.steps.extend(steps);
            answer.status = AnswerStatus::Running;
            let engine = engines.iter().find(|(p, _)| *p == answer.provider);
            let engine = engine.map(|(_, e)| e.clone()).unwrap_or_default();
            (answer.model, answer.effort) = (engine.model, engine.effort);
            answer.fast = engine.fast;
            (answer.error, answer.stopped_by, answer.saved) = (None, None, false);
        }
        if going.is_empty() {
            return false;
        }
        job.unread = false;
        job.updated_at = now_millis();
        let prompts: Vec<_> = going
            .into_iter()
            .map(|(key, provider, story, cut)| {
                let seen = job.sessions.get(&provider).map_or(0, |s| s.turns);
                let prompt = match seen >= job.turns.len() {
                    true if cut.is_empty() => job.other_answers(provider) + &prompt,
                    true => format!("{}{cut}\n\n{prompt}", job.other_answers(provider)),
                    false => to_model::so_far(&job.news(provider), &story, &prompt),
                };
                (key, prompt)
            })
            .collect();
        self.save_job(id, cx);
        for (key, prompt) in prompts {
            self.rewrite(&key, cx);
            self.places.remove(&key);
            self.start_answer(key, Some(prompt), cx);
        }
        cx.notify();
        true
    }

    fn send_while_running(&mut self, prompt: String, cx: &mut Context<Self>) {
        let Some(job) = self.selected.clone().and_then(|id| self.job_mut(&id)) else {
            return;
        };
        job.queue.push(prompt.clone());
        let id = job.id.clone();
        if self.is_heard(&id) {
            for (_, running) in self.running.iter().filter(|(key, _)| key.0 == id) {
                running.asides.try_send(prompt.clone()).ok();
            }
        }
        self.notice = None;
        self.save_job(&id, cx);
        cx.notify();
    }

    fn is_heard(&self, id: &str) -> bool {
        let turns = self.job(id).map_or(&[][..], |job| &job.turns);
        let answers = turns.last().into_iter().flat_map(|turn| &turn.answers);
        let mut working = answers.enumerate().filter(|(ix, answer)| {
            let key = (id.to_string(), turns.len() - 1, *ix);
            answer.status == AnswerStatus::Running && !self.to_check.contains_key(&key)
        });
        working
            .next()
            .is_some_and(|(_, a)| a.provider != Provider::Chatgpt)
            && working.next().is_none()
    }

    pub fn stop(&mut self, by: &str, cx: &mut Context<Self>) {
        if let Some(id) = self.selected.clone() {
            self.stop_job(&id, by, cx);
        }
    }

    fn stop_job(&mut self, id: &str, by: &str, cx: &mut Context<Self>) {
        let id = id.to_string();
        self.stop_under(&id, by, cx);
        self.running.retain(|key, task| {
            if key.0 == id {
                task.task.abort();
            }
            key.0 != id
        });
        self.to_check.retain(|key, _| key.0 != id);
        self.drop_questions(&id);
        if let Some(job) = self.job_mut(&id) {
            for answer in job.turns.iter_mut().flat_map(|t| &mut t.answers) {
                if answer.status == AnswerStatus::Running {
                    answer.status = AnswerStatus::Stopped;
                    answer.stopped_by = Some(by.into());
                    answer
                        .steps
                        .iter_mut()
                        .for_each(|step| step.running = false);
                }
            }
        }
        let stopped: Vec<_> = self.written.keys().filter(|k| k.0 == id).cloned().collect();
        stopped.iter().for_each(|key| self.rewrite(key, cx));
        self.save_job(&id, cx);
        let goes_on = self.send_queue(&id, cx);
        if !goes_on && self.job(&id).is_some_and(|job| job.under.is_some()) {
            self.agent_rests(&id, cx);
        }
        cx.notify();
    }

    fn retry(&mut self, key: AnswerKey, cx: &mut Context<Self>) {
        let Some(provider) = self.answer_mut(&key).map(|a| a.provider) else {
            return;
        };
        if !self.has_agent(provider) {
            self.show_notice(to_user::agent_missing_now(provider), cx);
            return;
        }
        self.restore_if_trashed(&key.0, cx);
        let engine = self.engine_in(&self.picks_of(Some(&key.0)), provider);
        if let Some(job) = self.job_mut(&key.0) {
            job.sessions.remove(&provider);
        }
        if let Some(answer) = self.answer_mut(&key) {
            let mut said = std::mem::take(&mut answer.steps);
            said.retain(|step| step.tool.is_none());
            said.iter_mut().for_each(|step| step.at = 0);
            *answer = Answer {
                reads: answer.reads,
                checks: answer.checks,
                ..Answer::running(provider, engine)
            };
            answer.steps = said;
        }
        self.written.remove(&key);
        self.shows.retain(|(answer, _), _| *answer != key);
        self.save_job(&key.0, cx);
        self.start_answer(key, None, cx);
        cx.notify();
    }

    fn ask_to_check(&mut self, author: Provider, checker: Provider, cx: &mut Context<Self>) {
        let prompt = to_model::check_answer(author);
        self.send(prompt, vec![checker], cx);
    }

    pub fn merge(&mut self, authors: &[Provider], by: Provider, cx: &mut Context<Self>) {
        let prompt = to_model::merge_answers(authors);
        self.send(prompt, vec![by], cx);
    }

    fn save_to_beyin(&mut self, key: AnswerKey, cx: &mut Context<Self>) {
        let Some(vault) = self.settings.vault.clone() else {
            self.show_notice(to_user::PICK_NOTES_FIRST, cx);
            return;
        };
        let Some(turn) = self.job(&key.0).and_then(|j| j.turns.get(key.1)) else {
            return;
        };
        let answer = &turn.answers[key.2];
        let summary = to_user::saved_answer(
            attach::split(&turn.prompt).0,
            answer.provider,
            &answer.words(),
        );
        let notes = turn.notes.clone();
        let event_id = note_id(&key);
        let task = self
            .backend
            .runtime
            .spawn(async move { beyin::save(&vault, &event_id, &summary, &notes).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(Ok(())) => {
                        if let Some(answer) = this.answer_mut(&key) {
                            answer.saved = true;
                        }
                        this.save_job(&key.0, cx);
                    }
                    Ok(Err(error)) => this.show_notice(to_user::not_saved(&error), cx),
                    Err(_) => this.show_notice(to_user::NOT_SAVED, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn page_is_open(&self) -> bool {
        self.settings_page.is_some() || self.notes_page.is_some()
    }

    fn open_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_trash = true;
        self.enter_list(window, cx);
        cx.notify();
    }

    pub fn notes_page(&self) -> Option<&Entity<NotesPage>> {
        self.notes_page.as_ref().map(|(page, _)| page)
    }

    pub fn open_notes(
        &mut self,
        wanted: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(vault) = self.settings.vault.clone() else {
            return;
        };
        self.close_menu();
        let page = cx.new(|_| NotesPage::new(vault.join("receipts"), wanted));
        let subscription =
            cx.subscribe_in(&page, window, |this, _, event, window, cx| match event {
                NotesEvent::Chat(id) if this.job(id).is_none() => {
                    this.show_notice(to_user::CHAT_IS_GONE, cx)
                }
                NotesEvent::Chat(id) => this.select(Some(id.clone()), window, cx),
                NotesEvent::File(path) => {
                    this.backend.runtime.spawn(link::open(path.clone()));
                }
                NotesEvent::Close => this.close_page(window, cx),
            });
        let read = self
            .backend
            .runtime
            .spawn_blocking(move || beyin::saved(&vault));
        let filled = page.downgrade();
        cx.spawn(async move |_, cx| {
            if let Ok(notes) = read.await {
                filled.update(cx, |page, cx| page.fill(notes, cx)).ok();
            }
        })
        .detach();
        self.settings_page = None;
        self.notes_page = Some((page, subscription));
        self.notice = None;
        cx.notify();
    }

    fn set_vault(&mut self, vault: Option<PathBuf>, cx: &mut Context<Self>) {
        self.settings.vault_off = vault.is_none();
        if vault.is_some() {
            self.backend.installed_vault = vault.clone();
        }
        self.settings.vault = vault;
        self.save_settings(cx);
    }

    fn install_vault(&mut self, cx: &mut Context<Self>) {
        if self.installing_vault {
            return;
        }
        self.installing_vault = true;
        let task = self.backend.runtime.spawn(beyin::install());
        cx.spawn(async move |this, cx| {
            let result = match task.await {
                Ok(result) => result.map_err(|error| error.to_string()),
                Err(_) => Err(to_user::NOTES_NOT_INSTALLED.to_string()),
            };
            this.update(cx, |this, cx| {
                this.installing_vault = false;
                match (&this.settings_page, result) {
                    (Some((page, _)), result) => {
                        page.clone()
                            .update(cx, |page, cx| page.install_finished(result, cx));
                    }
                    (None, Ok(vault)) => this.set_vault(Some(vault), cx),
                    (None, Err(error)) => this.show_notice(error, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn sign_in(&mut self, name: String, url: String, cx: &mut Context<Self>) {
        let root = self.backend.store.root().to_path_buf();
        let server = name.clone();
        let work = self.backend.runtime.spawn(async move {
            login::sign_in(&root, &server, &url, |page| {
                let mut open = std::process::Command::new("/usr/bin/open");
                crate::alone(|| open.arg(page).spawn())?.wait()?;
                Ok(())
            })
            .await
        });
        cx.spawn(async move |this, cx| {
            let result = match work.await {
                Ok(result) => result.map_err(|error| format!("{error:#}")),
                Err(error) => Err(error.to_string()),
            };
            this.update(cx, |this, cx| {
                if let Some((page, _)) = &this.settings_page {
                    page.update(cx, |page, cx| page.sign_in_finished(&name, result, cx));
                }
            })
            .ok();
        })
        .detach();
    }

    fn close_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.selected.clone();
        self.select(selected, window, cx);
    }

    fn change_folders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings(window, cx);
        if let Some((page, _)) = &self.settings_page {
            page.update(cx, |page, cx| page.show_window_tab(cx));
        }
    }

    pub fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu();
        self.read_models(cx);
        let page = cx.new(|cx| {
            SettingsPage::new(
                (self.settings.clone(), self.shelf.areas.clone()),
                &self.backend.agents,
                (self.backend.installed_vault.clone(), self.installing_vault),
                self.permits.clone(),
                &self.models,
                window,
                cx,
            )
        });
        let subscription =
            cx.subscribe_in(&page, window, |this, _, event, window, cx| match event {
                SettingsEvent::AskFirst(ask) => {
                    this.settings.ask_first = *ask;
                    this.save_settings(cx);
                }
                SettingsEvent::Background(on, after) => {
                    this.settings.to_background = *on;
                    this.settings.background_after = *after;
                    this.save_settings(cx);
                }
                SettingsEvent::Scans(disk, table) => {
                    let settings = &mut this.settings;
                    (settings.stop_disk_scans, settings.scan_depth) = *disk;
                    (settings.stop_table_scans, settings.scan_rows) = *table;
                    this.save_settings(cx);
                }
                SettingsEvent::SideAfter(after) => {
                    this.settings.side_after = *after;
                    this.save_settings(cx);
                }
                SettingsEvent::FileFolders(folders) => {
                    this.settings.file_folders = folders.clone();
                    this.save_settings(cx);
                }
                SettingsEvent::AreaFolder(id, folder) => {
                    this.set_area_folder(id, folder.clone(), cx);
                }
                SettingsEvent::GoOnAtReset(on) => {
                    this.settings.go_on_at_reset = *on;
                    this.save_settings(cx);
                    if !on {
                        this.cancel_limit_watches(|_| true);
                    }
                }
                SettingsEvent::Model(provider, model) => {
                    let put =
                        |this: &Self, p: &mut Picks| this.put_model(p, *provider, model.clone());
                    this.set_usual(*provider, put, cx);
                }
                SettingsEvent::Effort(provider, level) => {
                    let put =
                        |this: &Self, p: &mut Picks| this.put_effort(p, *provider, level.clone());
                    this.set_usual(*provider, put, cx);
                }
                SettingsEvent::Vault(vault) => {
                    this.set_vault(vault.clone(), cx);
                }
                SettingsEvent::Permit(permit, yes) => this.allow_for_good(permit, *yes, cx),
                SettingsEvent::InstallVault => this.install_vault(cx),
                SettingsEvent::SignIn(name, url) => this.sign_in(name.clone(), url.clone(), cx),
                SettingsEvent::Keys => {
                    this.show_keys = true;
                    cx.notify();
                }
                SettingsEvent::Trash => {
                    this.close_page(window, cx);
                    this.open_trash(window, cx);
                }
                SettingsEvent::Close => this.close_page(window, cx),
            });
        self.notes_page = None;
        self.settings_page = Some((page, subscription));
        self.notice = None;
        cx.notify();
    }

    fn rewrite(&mut self, key: &AnswerKey, cx: &mut Context<Self>) {
        let Some(old) = self.written.remove(key) else {
            return;
        };
        let Some(answer) = self.answer_mut(key) else {
            return;
        };
        let growing = answer.status == AnswerStatus::Running;
        let (text, drawings) = (answer.text.clone(), answer.drawings.len());
        let mut parts = Vec::new();
        let mut from = 0;
        for (ix, step) in answer.steps.iter().enumerate() {
            let at = text.floor_char_boundary(step.at).max(from);
            parts.extend(figure::split(&text[from..at], false).into_iter().map(Err));
            from = at;
            match (step.tool, parts.last_mut()) {
                (None, _) => parts.push(Ok(Piece::Said(ix))),
                (Some(_), Some(Ok(Piece::Did(steps)))) => steps.end = ix + 1,
                _ => parts.push(Ok(Piece::Did(ix..ix + 1))),
            }
        }
        parts.extend(figure::split(&text[from..], growing).into_iter().map(Err));
        let mut old = old.into_iter();
        let mut figures = 0;
        let mut pieces = Vec::new();
        for part in parts {
            let before = old.next();
            let part = match part {
                Ok(piece) => {
                    pieces.push(piece);
                    continue;
                }
                Err(part) => part,
            };
            pieces.push(match part {
                figure::Part::Unfinished => Piece::Unfinished,
                figure::Part::Choices(lines) => Piece::Choices(figure::choice_lines(lines)),
                figure::Part::Text(text) => match before {
                    Some(Piece::Text(state, shown)) if text.len() >= shown => {
                        if text.len() > shown {
                            state.update(cx, |state, cx| state.push_str(&text[shown..], cx));
                        }
                        Piece::Text(state, text.len())
                    }
                    _ => {
                        let state = cx.new(|cx| TextViewState::markdown(text, cx));
                        Piece::Text(state, text.len())
                    }
                },
                figure::Part::Figure(source) => {
                    let key = (key.clone(), drawings + figures);
                    figures += 1;
                    if !self.shows.contains_key(&key) {
                        let floor = self.floor.clone();
                        let show = cx.new(|cx| Show::new(source, floor, cx));
                        cx.observe(&show, |_, _, cx| cx.notify()).detach();
                        self.shows.insert(key.clone(), show);
                    }
                    Piece::Figure(key)
                }
            });
        }
        self.written.insert(key.clone(), pieces);
    }

    fn go_to_end(&mut self, cx: &mut Context<Self>) {
        if self.selected.is_none() || !self.arrows_are_free(cx) {
            cx.propagate();
            return;
        }
        let here = self.selected.clone();
        let places = self.places.iter_mut();
        let places = places.filter(|(key, _)| here.as_ref() == Some(&key.0));
        places.for_each(|(_, place)| place.go_to_end());
        cx.notify();
    }

    fn toggle_steps(&mut self, steps: (AnswerKey, usize, bool), cx: &mut Context<Self>) {
        let open = !self.open_steps.remove(&steps);
        // The pressed line stays where it is; what opens goes down from it.
        if let Some(place) = self.places.get_mut(&steps.0) {
            place.loose = true;
            place.closed = (!open).then(Instant::now);
        }
        let way = unfold::turn(open, self.step_moves.get(&steps), cx);
        self.step_moves.retain(|_, way| !way.is_over());
        if let Some(way) = way {
            self.step_moves.insert(steps.clone(), way);
        }
        if open {
            self.open_steps.insert(steps);
        }
        cx.notify();
    }

    /// How much of some steps is out, from 0 to 1.
    fn steps_out(&self, steps: &(AnswerKey, usize, bool)) -> f32 {
        unfold::share(self.open_steps.contains(steps), self.step_moves.get(steps))
    }

    fn pieces(&mut self, key: &AnswerKey, cx: &mut Context<Self>) -> Vec<Piece> {
        if !self.written.contains_key(key) {
            self.written.insert(key.clone(), Vec::new());
            self.rewrite(key, cx);
        }
        self.written.get(key).cloned().unwrap_or_default()
    }
}
