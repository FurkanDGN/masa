mod aside;
mod desk;
mod list;
mod recents;
mod scroll;
mod settings;
mod show;
mod view;

use crate::texts::{to_model, to_user};
use crate::{
    agents::{self, Agents, Event, Request},
    alarm,
    alarm::Alarm,
    approval::{self, Pending},
    attach, beyin, figure,
    follow::{self, Follow, Offer},
    island::{self, Island, Press},
    limits::{self, Limit},
    link::{self, Target},
    login,
    mascot::{self, Mood},
    model::{
        Answer, AnswerStatus, Drawing, Job, Provider, Session, Step, Tool, Turn, Waiting,
        now_millis, title_from,
    },
    models::{self, Model},
    permits::{self, Permit, Permits, Refused},
    shelf::Shelf,
    store::{Settings, Store},
    watch::{self, Watch},
};
use gpui_kit::{
    component::{
        Theme,
        input::{InputEvent, InputState, TextareaState},
        text::TextViewState,
    },
    *,
};
use list::{Naming, Row};
use settings::{SettingsEvent, SettingsPage};
use show::Show;
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{runtime::Handle, task::AbortHandle};

actions!(
    masa,
    [
        NewJob,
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
        ListSort,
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

/// How often the menu bar may change.
const ISLAND_APART: Duration = Duration::from_secs(1);
const MODELS_APART: u64 = 6 * 60 * 60 * 1000;
/// The pointer has to rest this long, and may be away this long.
const HOVER: Duration = Duration::from_millis(180);
/// How often Masa sees whether something it waits for is due.
const WATCH: Duration = Duration::from_secs(3);
/// Milliseconds after which an open list, or a finished answer, asks for the limits again.
const LIMITS_FRESH: u64 = 30 * 1000;
const LIMITS_APART: u64 = 5 * 60 * 1000;
/// From this percent on a limit is shown beside its agent.
const NEARLY_FULL: u32 = 80;
/// How often the helper checks whether it is time to look around.
const CHECK: Duration = Duration::from_secs(60);
/// Notification tag for what the helper says.
const HELPER: &str = "maskot";
const CHEER: Duration = Duration::from_secs(4);
/// Longer than the pause before a held key starts repeating.
const HELD: Duration = Duration::from_millis(600);
/// Two presses of ⌘ within this time count as one gesture.
const DOUBLE_TAP: Duration = Duration::from_millis(400);

/// The list has the keyboard.
const LIST: Option<&str> = Some("RailList");

/// The library's own selection color is lost on the dark cards.
pub fn follow_system(window: &mut Window, cx: &mut App) {
    Theme::sync_system_appearance(Some(window), cx);
    Theme::update(cx, |theme| theme.selection = hsla(0.6, 0.9, 0.6, 0.45));
}

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-n", NewJob, None),
        KeyBinding::new("cmd-enter", AllowAction, None),
        KeyBinding::new("cmd-f", FindJob, None),
        KeyBinding::new("escape", Escape, None),
        KeyBinding::new("cmd-shift-backspace", TrashJob, None),
        KeyBinding::new("cmd-l", ToggleList, None),
        KeyBinding::new("cmd-shift-n", NewProject, None),
        KeyBinding::new("cmd-alt-n", NewArea, None),
        KeyBinding::new("up", ListUp, LIST),
        KeyBinding::new("down", ListDown, LIST),
        KeyBinding::new("down", ListDown, Some("RailSearch > Input")),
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
        KeyBinding::new("cmd-shift-s", ListSort, LIST),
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
        // In the text box these move the cursor, so there they step only while it is empty.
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
        // The same two keys on a Turkish Q keyboard.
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

/// Every agent knows what is ringing, in a line each.
fn with_alarms(prompt: String, alarms: &[alarm::Alarm]) -> String {
    if alarms.is_empty() {
        return prompt;
    }
    let lines: Vec<_> = alarms.iter().take(5).map(|a| a.line()).collect();
    to_model::with_alarms(&lines.join("\n"), &prompt)
}

/// Where the user is in a long answer.
#[derive(Default)]
struct Place {
    scroll: ScrollHandle,
    /// The user went up to read; new text must not pull them down.
    loose: bool,
    moved: bool,
    /// Size of the answer when its end was last on the screen.
    size: Option<usize>,
    changed: Option<Instant>,
}

impl Place {
    fn go_to_end(&mut self) {
        (self.loose, self.moved, self.size) = (false, false, Some(0));
    }
}

pub struct Backend {
    pub store: Store,
    pub agents: Agents,
    pub runtime: Handle,
    /// Beyin vault already installed on this Mac.
    pub installed_vault: Option<PathBuf>,
}

/// Job id, turn index, answer index.
type AnswerKey = (String, usize, usize);
/// An answer and which of its drawings.
type DrawingKey = (AnswerKey, usize);

/// What an answer is made of, in the order it is read.
#[derive(Clone)]
enum Piece {
    /// With how much of it is already on screen.
    Text(Entity<TextViewState>, usize),
    Figure(DrawingKey),
    Choices(Vec<String>),
    /// Still being written.
    Unfinished,
    /// What the agent did between two pieces of text.
    Did(Range<usize>),
    /// The user's words, by step.
    Said(usize),
}

struct Running {
    task: AbortHandle,
    /// Reaches the agent while it works.
    asides: async_channel::Sender<String>,
}

/// A job or a project held by the mouse.
#[derive(Clone)]
struct RowDrag {
    row: Row,
    name: SharedString,
}

/// An area held by the mouse.
#[derive(Clone)]
struct AreaDrag {
    id: String,
    name: SharedString,
}

/// An answer card held by the mouse.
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
    /// The long question is shown in full.
    whole_prompt: bool,
    escaped: Option<Instant>,
    composer: Entity<TextareaState>,
    limits: HashMap<Provider, Result<Vec<Limit>, String>>,
    limits_read_at: u64,
    permits: Permits,
    models: HashMap<Provider, Result<Vec<Model>, String>>,
    models_read_at: u64,
    /// Whose models are on the screen.
    choosing: Option<Provider>,
    over_agent: Option<Provider>,
    over_models: bool,
    /// Opens or closes the models a moment after the pointer moved.
    pointing: Option<Task<()>>,
    watches: Vec<Watch>,
    /// Watches whose command runs right now.
    looking_at: HashSet<String>,
    show_limits: bool,
    /// Pictures and files waiting beside the typed text.
    attached: Vec<PathBuf>,
    written: HashMap<AnswerKey, Vec<Piece>>,
    shows: HashMap<DrawingKey, Entity<Show>>,
    /// Which figure is playing by itself.
    floor: show::Floor,
    running: HashMap<AnswerKey, Running>,
    /// Groups of steps, and single steps, the user opened; by the step they start with.
    open_steps: HashSet<(AnswerKey, usize, bool)>,
    /// Checks that wait for the answer they look at, with what the agent reads when it goes on.
    to_check: HashMap<AnswerKey, Option<String>>,
    /// Jobs whose title is being thought of.
    being_named: HashSet<String>,
    /// How far down the user is in each answer on the screen.
    places: HashMap<AnswerKey, Place>,
    /// The job that was open when the agents were last picked by hand.
    picked_in: Option<String>,
    /// Other jobs that wait for the user, oldest first.
    toasts: Vec<aside::Toast>,
    reply_box: Entity<InputState>,
    /// The pointer is on the pill; `None` until it first was.
    peeking: Option<bool>,
    recents: recents::Recents,
    talk: desk::Talk,
    talk_box: Entity<InputState>,
    open_groups: HashSet<desk::Group>,
    alarms: Vec<Alarm>,
    settings_page: Option<(Entity<SettingsPage>, Subscription)>,
    notice: Option<SharedString>,
    /// Turn on screen; `None` is the latest one.
    viewing: Option<usize>,
    open_card: Option<usize>,
    previous_card: Option<usize>,
    rail_open: bool,
    /// Projects whose every job shows in the list.
    whole: HashSet<String>,
    /// Opens the rail if the pointer is still on it by then.
    rail_waits: Option<Task<()>>,
    shelf: Shelf,
    /// The keyboard is in the list, which keeps the rail open.
    navigating: bool,
    cursor: Option<Row>,
    /// Picked up with ⌘X, not put down yet.
    held: Option<Row>,
    naming: Option<Naming>,
    name: Entity<InputState>,
    rail_focus: FocusHandle,
    rail_scroll: UniformListScrollHandle,
    search: Entity<InputState>,
    /// The rail stays open while the user searches.
    searching: bool,
    show_trash: bool,
    /// Drawing that fills the window.
    stage: Option<DrawingKey>,
    stage_focus: FocusHandle,
    /// Keeps the shortcuts alive while the text box is off the screen.
    desk_focus: FocusHandle,
    /// Picture each drawing is showing.
    pictures: HashMap<DrawingKey, usize>,
    /// Drawing the arrows move through; the first one until another is touched.
    touched: Option<DrawingKey>,
    follow: Follow,
    /// The helper is looking for something right now.
    looking: bool,
    /// Failed looks at the alarm list in a row; the user may be off the VPN.
    alarms_missed: u32,
    moods: HashMap<Mood, Arc<RenderImage>>,
    still: Option<Arc<RenderImage>>,
    happy: Option<Task<()>>,
    /// Runs while the helper waves for a new question; then it stands still.
    waving: Option<Task<()>>,
    show_keys: bool,
    /// Runs while ⌘ alone is held.
    modifiers: Modifiers,
    /// When ⌘ was last pressed on its own.
    tapped: Option<Instant>,
    dragging: Option<CardDrag>,
    /// Permission questions, oldest first.
    questions: Vec<Pending>,
    new_folder: Option<PathBuf>,
    /// Project the next job goes into, when the user started it there.
    new_in: Option<String>,
    /// Text typed before any job is selected.
    new_draft: String,
    installing_vault: bool,
    window_active: bool,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub fn new(backend: Backend, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut problems = Vec::new();
        let mut settings = backend.store.settings().unwrap_or_else(|error| {
            problems.push(to_user::settings_unreadable(&error));
            Settings::default()
        });
        if settings.targets.is_empty() {
            let mut found = Provider::ALL.into_iter().filter(|p| backend.agents.has(*p));
            settings.targets.extend(found.next());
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
        let composer = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 8)
                .submit_on_enter(true)
                .placeholder(to_user::PROMPT)
        });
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
        let kept = jobs.iter().filter(|j| j.trashed_at.is_none());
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
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => this.open_first_match(window, cx),
                _ => {}
            }),
            cx.subscribe_in(
                &composer,
                window,
                |this, _, event, window, cx| match event {
                    InputEvent::PressEnter { shift: false, .. } => this.submit(window, cx),
                    InputEvent::Change => cx.notify(),
                    _ => {}
                },
            ),
            cx.observe_keystrokes(|this, event, _, _| {
                // GPUI reports ⌘ pressed and released on its own as a key of this name.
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
        let new_folder = settings.folder.clone().filter(|f| f.is_dir());
        Self {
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
            choosing: None,
            over_agent: None,
            over_models: false,
            pointing: None,
            watches: Vec::new(),
            looking_at: HashSet::new(),
            show_limits: false,
            written: HashMap::new(),
            shows: HashMap::new(),
            floor: Default::default(),
            running: HashMap::new(),
            open_steps: HashSet::new(),
            to_check: HashMap::new(),
            being_named: HashSet::new(),
            places: HashMap::new(),
            picked_in: None,
            toasts: Vec::new(),
            reply_box,
            peeking: None,
            talk: desk::Talk::default(),
            talk_box,
            open_groups: HashSet::new(),
            alarms,
            settings_page: None,
            notice: (!problems.is_empty()).then(|| problems.join(" ").into()),
            viewing: None,
            open_card: None,
            previous_card: None,
            rail_open: false,
            whole: HashSet::new(),
            rail_waits: None,
            shelf,
            navigating: false,
            cursor: None,
            held: None,
            naming: None,
            name,
            rail_focus: cx.focus_handle(),
            rail_scroll: UniformListScrollHandle::new(),
            search,
            searching: false,
            show_trash: false,
            stage: None,
            whole_prompt: false,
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
            new_folder,
            new_in: None,
            new_draft: String::new(),
            installing_vault: false,
            window_active: window.is_window_active(),
            _subscriptions: subscriptions,
        }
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
            while let Ok(pending) = rx.recv().await {
                if this
                    .update(cx, |this, cx| this.question_arrived(pending, cx))
                    .is_err()
                {
                    listener.abort();
                    return;
                }
            }
            this.update(cx, |this, cx| this.show_notice(to_user::DOOR_FAILED, cx))
                .ok();
        })
        .detach();
    }

    /// Opens a drawing over the whole window, or closes it.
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

    /// Picture or step on show, and how many there are.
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

    /// Next or previous picture; past the end it goes on to the answer's next drawing.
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

    /// The drawing the arrows would move, if the question on screen has one.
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

    /// The plain arrows belong to the text box while something is written in it.
    fn arrow_picture(&mut self, by: isize, window: &Window, cx: &mut Context<Self>) {
        let writing = self.composer.focus_handle(cx).is_focused(window);
        match self.drawing_at_hand(cx) {
            Some(key) if writing && self.arrows_are_free(cx) => self.step_picture(key, by, cx),
            _ => cx.propagate(),
        }
    }

    /// Picture the first drawing of the question on screen is showing.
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

    fn question_arrived(&mut self, pending: Pending, cx: &mut Context<Self>) {
        let ask_first = self.settings.ask_first;
        let allowed = self.permits.allows(&pending.question.permit);
        // Dropping the question answers it with no.
        let Some(job) = self.job_mut(&pending.question.job) else {
            return;
        };
        if !job.is_running() {
            return;
        }
        if !ask_first || allowed {
            pending.reply.send(true).ok();
            return;
        }
        job.asking = true;
        let text = to_user::permission_waits(&pending.question.reason);
        self.notify_user(Some(&pending.question.job), &text, cx);
        let id = pending.question.job.clone();
        self.questions.push(pending);
        self.tell_of(&id, cx);
        cx.notify();
    }

    pub fn question(&self) -> Option<&approval::Question> {
        let id = self.selected.as_ref()?;
        let mut questions = self.questions.iter().map(|p| &p.question);
        questions.find(|q| q.job == *id)
    }

    pub fn answer_question(&mut self, yes: bool, cx: &mut Context<Self>) {
        if let Some(id) = self.selected.clone() {
            self.answer_question_of(&id, yes, cx);
        }
    }

    fn answer_question_of(&mut self, id: &str, yes: bool, cx: &mut Context<Self>) {
        let Some(ix) = self.questions.iter().position(|p| p.question.job == id) else {
            return;
        };
        let Pending { question, reply } = self.questions.remove(ix);
        reply.send(yes).ok();
        if !yes {
            self.note_refusal(id, question.agent, question.reason, question.permit, cx);
        }
        let more = self.questions.iter().any(|p| p.question.job == id);
        if let Some(job) = self.job_mut(id) {
            job.asking = more;
        }
        cx.notify();
    }

    /// Keeps the place in the menu bar up to date and does what is pressed there.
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
        // What was on the screen when it was pressed may have been settled since.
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

    /// Lets it through from now on, or asks again when `yes` is false.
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
        self.questions.retain(|p| p.question.job != id);
        if let Some(job) = self.job_mut(id) {
            job.asking = false;
        }
    }

    fn folder(&self) -> Option<&PathBuf> {
        match self.selected_job() {
            Some(job) => job.folder.as_ref(),
            None => self.new_folder.as_ref(),
        }
    }

    pub fn set_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.settings.folder = Some(folder.clone());
        self.save_settings(cx);
        match self.selected.clone() {
            Some(id) => {
                if let Some(job) = self
                    .job_mut(&id)
                    .filter(|j| j.folder.as_ref() != Some(&folder))
                {
                    job.folder = Some(folder);
                    // A session belongs to the folder it started in.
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

    /// Folders become the job's folder, everything else goes along with the next message.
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

    /// False leaves the clipboard to the text box.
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
        // Copied text often brings a picture of itself.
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

    fn toggle_limits(&mut self, cx: &mut Context<Self>) {
        self.show_limits = !self.show_limits;
        if self.show_limits {
            self.read_limits(LIMITS_FRESH, cx);
        }
        cx.notify();
    }

    /// Asks every agent, unless that was done less than `apart` milliseconds ago.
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
                    // A list that could not be read again is still better than none.
                    if models.is_ok() || !matches!(this.models.get(&provider), Some(Ok(_))) {
                        if let Some((page, _)) = &this.settings_page {
                            let models = models.clone();
                            page.update(cx, |page, cx| page.set_models(provider, models, cx));
                        }
                        this.models.insert(provider, models);
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    /// The pointer came over an agent's button, or left it.
    pub fn point_at(&mut self, provider: Provider, over: bool, cx: &mut Context<Self>) {
        if over {
            self.over_agent = Some(provider);
            self.read_models(cx);
        } else if self.over_agent == Some(provider) {
            self.over_agent = None;
        }
        self.settle_models(cx);
    }

    /// The same for the open list of models.
    pub fn point_at_models(&mut self, over: bool, cx: &mut Context<Self>) {
        self.over_models = over;
        self.settle_models(cx);
    }

    /// Button and list tell of the pointer in any order, so only where it rests counts.
    fn settle_models(&mut self, cx: &mut Context<Self>) {
        self.pointing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOVER).await;
            this.update(cx, |this, cx| {
                let open = this.choosing.filter(|_| this.over_models);
                let open = this.over_agent.or(open);
                if this.choosing != open {
                    this.choosing = open;
                    this.over_models = false;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    pub fn choosing(&self) -> Option<Provider> {
        self.choosing
    }

    /// Whoever picks a model wants its answer too.
    pub fn choose_model(&mut self, provider: Provider, id: String, cx: &mut Context<Self>) {
        if !self.settings.targets.contains(&provider) {
            self.settings.targets.push(provider);
            self.settings.targets.sort();
        }
        (self.choosing, self.pointing) = (None, None);
        (self.over_agent, self.over_models) = (None, false);
        self.set_model(provider, id, cx);
    }

    fn set_model(&mut self, provider: Provider, id: String, cx: &mut Context<Self>) {
        match id.is_empty() {
            true => drop(self.settings.models.remove(&provider)),
            false => drop(self.settings.models.insert(provider, id)),
        }
        self.save_settings(cx);
        cx.notify();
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

    /// The fullest limit, once it is worth knowing without asking.
    fn nearly_full(&self, provider: Provider) -> Option<u32> {
        let limits = self.limits.get(&provider)?.as_ref().ok()?;
        let now = now_millis() / 1000;
        let current = limits.iter().filter(|l| l.resets.is_none_or(|at| at > now));
        current
            .map(|l| l.used)
            .max()
            .filter(|used| *used >= NEARLY_FULL)
    }

    /// Looks at everything agents wait for, and wakes them when there is something.
    pub fn watch(&mut self, cx: &mut Context<Self>) {
        let root = self.backend.store.root().to_path_buf();
        let watches = watch::all(&root);
        for watch in &watches {
            let job = self.job(&watch.job);
            // Its file could not be read this time; that is no reason to forget the watch.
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
        if let Some(text) = self.follow.ring() {
            self.notify_user(None, &text, cx);
            self.wave(cx);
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
        // Kept first, so that nothing wakes the agent twice.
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

    /// The agent goes on by itself once its limit starts over.
    fn rest_until(&mut self, job: &str, agent: Provider, resets: u64, cx: &mut Context<Self>) {
        let watch = Watch::for_limit(job, agent, to_user::GOES_ON_AT_RESET, resets);
        self.watches.retain(|kept| kept.id != watch.id);
        match watch.add(self.backend.store.root()) {
            Ok(()) => self.watches.push(watch),
            Err(error) => self.show_notice(format!("{error:#}"), cx),
        }
        cx.notify();
    }

    /// The agent did not say when its limit starts over, so its program is asked.
    fn rest_when_known(&mut self, key: &AnswerKey, agent: Provider, cx: &mut Context<Self>) {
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
                    this.rest_until(&key.0, agent, resets, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn end_rests(&mut self, over: impl Fn(&Watch) -> bool) {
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

    /// Where the agents of this job work.
    fn folder_of(&self, job: &Job) -> PathBuf {
        let own = || self.backend.store.root().join("calisma");
        job.folder.clone().unwrap_or_else(own)
    }

    /// Opens a link of an answer; `id` is the job it was written in.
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
        if !self.window_active || self.settings_page.is_some() {
            return;
        }
        let Some(id) = self.selected.clone() else {
            return;
        };
        if self.job(&id).is_some_and(|j| j.unread && !j.is_running()) {
            if let Some(job) = self.job_mut(&id) {
                job.unread = false;
            }
            self.save_job(&id, cx);
            cx.notify();
        }
    }

    pub fn select(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.stash_draft(cx);
        self.searching = false;
        self.navigating = false;
        self.held = None;
        self.new_in = None;
        self.stage = None;
        self.whole_prompt = false;
        if let Some(stub) = id
            .as_deref()
            .and_then(|id| self.job(id))
            .filter(|j| j.archived)
        {
            match self.backend.store.archived_job(&stub.id) {
                Ok(whole) => {
                    if let Some(job) = self.job_mut(&whole.id) {
                        let trashed_at = job.trashed_at;
                        *job = Job {
                            trashed_at,
                            ..whole
                        };
                    }
                }
                Err(error) => {
                    self.show_notice(to_user::old_job_not_opened(&error), cx);
                    return;
                }
            }
        }
        if let Some(id) = id.as_deref().filter(|_| !self.show_trash) {
            self.show_place(id, cx);
        }
        if let Some(id) = &id {
            self.has_looked(id);
        }
        self.selected = id;
        self.settings_page = None;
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

    fn show_latest(&mut self) {
        self.places.clear();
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

    /// Puts the typed text aside as its own job, without leaving the current one.
    pub fn park(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        let id = job.id.clone();
        self.jobs.insert(0, job);
        self.save_job(&id, cx);
        self.place_new(&id, cx);
        self.attached.clear();
        self.set_draft(String::new(), cx);
        self.composer
            .update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }

    /// Deleted for good after thirty days; until then it can be taken back.
    pub fn trash(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.job(id).is_some_and(Job::is_running) {
            self.show_notice(to_user::STILL_RUNNING, cx);
            return;
        }
        if self.selected.as_deref() == Some(id) {
            self.select(None, window, cx);
        }
        self.set_trashed(id, Some(now_millis()), cx);
    }

    pub fn restore(&mut self, id: &str, cx: &mut Context<Self>) {
        self.set_trashed(id, None, cx);
        self.settle(id, cx);
    }

    /// Going on with a job in the trash takes it out of there.
    fn take_back(&mut self, id: &str, cx: &mut Context<Self>) {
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

    /// ⌘ pressed twice in a row, with nothing in between, opens and closes the shortcut sheet.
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

    /// The open card, or the first one with something to use.
    fn focused_answer(&self) -> Option<(AnswerKey, &Answer)> {
        let (turn, job) = (self.viewed_turn()?, self.selected_job()?);
        let answers = &job.turns[turn].answers;
        let ix = match self.open_card.filter(|ix| *ix < answers.len()) {
            Some(ix) => ix,
            None => answers.iter().position(Answer::is_shareable)?,
        };
        Some(((job.id.clone(), turn, ix), &answers[ix]))
    }

    /// Asking about answers only works on the latest, finished question.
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

    fn find_job(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.searching = true;
        self.search.update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    fn open_first_match(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.search.read(cx).value().to_string();
        let found = view::rail_order(&self.jobs, &query, self.show_trash);
        if let Some(id) = found.first().map(|j| j.id.clone()) {
            self.leave_search(window, cx);
            self.select(Some(id), window, cx);
        }
    }

    /// Escape closes what is on top; a waiting question gets a no; with nothing
    /// on top it stops the running answers.
    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.reply_box.focus_handle(cx).is_focused(window) {
            self.dismiss_toast(window, cx);
            return;
        }
        if std::mem::take(&mut self.show_limits) {
            cx.notify();
            return;
        }
        // A held key repeats: the press that closed something must not go on to stop the work.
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
        } else if !held && self.settings_page.is_none() && self.question().is_some() {
            self.answer_question(false, cx);
        } else if !held
            && self.settings_page.is_none()
            && self.selected_job().is_some_and(Job::is_running)
        {
            self.stop("Esc", cx);
        } else if !held && self.selected.is_none() && self.is_talking() {
            self.stop_talking(cx);
        }
    }

    fn leave_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.searching = false;
        self.navigating = false;
        self.search
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.composer
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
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

    /// The arrows with ⌘ belong to the text while there is some.
    fn arrows_are_free(&self, cx: &App) -> bool {
        !self.searching
            && self.settings_page.is_none()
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

    /// The helper wakes up with the window: it draws itself, then keeps an eye on things.
    pub fn wake_helper(&mut self, cx: &mut Context<Self>) {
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
        // One after another: together they would take the whole computer for a moment.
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
            while this.update(cx, |this, cx| this.watch(cx)).is_ok() {
                cx.background_executor().timer(WATCH).await;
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
                            this.wave(cx);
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

    /// Looks into new alarms by itself, so the user gets a cause and not just a name.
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
        let model = self.settings.model(provider);
        let look = follow::look(agents, provider, model, brief);
        let work = self.backend.runtime.spawn(look);
        cx.spawn(async move |this, cx| {
            let found = work.await.map_err(Into::into).flatten();
            this.update(cx, |this, cx| {
                this.looking = false;
                if let Ok(Some(found)) = found {
                    this.notify_user(None, &found.text, cx);
                    this.wave(cx);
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

    fn wave(&mut self, cx: &mut Context<Self>) {
        self.waving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CHEER).await;
            this.update(cx, |this, cx| {
                this.waving = None;
                cx.notify();
            })
            .ok();
        }));
    }

    fn cheer(&mut self, cx: &mut Context<Self>) {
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

    /// Goes to the empty desk, ready to talk to the helper.
    fn ask_helper(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.select(None, window, cx);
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
        let model = self.settings.model(provider);
        let work = self.backend.runtime.spawn(async move {
            let brief = tokio::task::spawn_blocking(move || follow.brief(&jobs, &store)).await?;
            follow::look(agents, provider, model, brief).await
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
                        this.wave(cx);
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

    /// Continues the job the reminder is about, or starts one for it.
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
            // Going on with its job may have taken it away already.
            if self.follow.current() == Some(&reminder) {
                self.follow.take();
            }
            self.save_follow(cx);
            self.cheer(cx);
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

    /// Tells the user through macOS, only while Masa is not in front. `job` opens on click;
    /// without one the helper does.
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

    /// Clicking a notification brings the window forward with what it was about.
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

    /// Back is towards older jobs, further down the list; forward is towards newer ones.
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
        let targets = &mut self.settings.targets;
        if let Some(ix) = targets.iter().position(|p| *p == provider) {
            targets.remove(ix);
        } else {
            targets.push(provider);
        }
        self.picked_in = self.selected.clone();
        self.save_settings(cx);
        cx.notify();
    }

    /// Picks who does the work; the others check it or only read.
    pub fn let_do(&mut self, provider: Provider, cx: &mut Context<Self>) {
        let targets = &mut self.settings.targets;
        if let Some(ix) = targets.iter().position(|p| *p == provider) {
            targets[..=ix].rotate_right(1);
        }
        self.save_settings(cx);
        cx.notify();
    }

    pub fn let_others_check(&mut self, check: bool, cx: &mut Context<Self>) {
        self.settings.others_check = check;
        self.save_settings(cx);
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = self.typed(cx);
        if prompt.is_empty() {
            return;
        }
        if self.send(prompt, self.settings.targets.clone(), cx) {
            self.new_draft.clear();
            self.attached.clear();
            self.set_draft(String::new(), cx);
            self.composer
                .update(cx, |state, cx| state.set_value("", window, cx));
        }
    }

    /// Returns false when nothing was sent, so the caller keeps the user's text.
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
            self.say_meanwhile(prompt, cx);
            return true;
        }
        self.ask(self.selected.clone(), prompt, label, targets, cx)
    }

    /// The agents were changed here while another one works. The choice is shared by all jobs,
    /// so one made elsewhere must not stop anybody.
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
        // Without the agent, asking only says so; nobody is stopped for that.
        if targets.iter().any(|agent| !self.has_agent(*agent)) {
            return self.ask(job, prompt, label, targets, cx);
        }
        let waiting = job.as_ref().and_then(|id| self.job_mut(id));
        let mut said = waiting.map_or_else(Vec::new, |job| std::mem::take(&mut job.queue));
        said.push(prompt);
        self.stop(to_user::HANDED_OVER, cx);
        self.ask(job, attach::merge(&said), label, targets, cx)
    }

    /// `job` is where the question goes; a new one without it.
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

        let answers = targets
            .iter()
            .enumerate()
            .map(|(ix, p)| Answer {
                // They share one folder, so only the first may change it; the others check it.
                reads: ix > 0,
                checks: ix > 0 && self.settings.others_check,
                ..Answer::running(*p, self.settings.model(*p))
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
        let id = match job.filter(|id| self.job(id).is_some()) {
            Some(id) => id,
            None => {
                let mut job = Job::new(&title);
                job.folder = self.new_folder.clone();
                let id = job.id.clone();
                self.jobs.insert(0, job);
                self.place_new(&id, cx);
                self.new_in = None;
                self.show_place(&id, cx);
                self.has_looked(&id);
                self.selected = Some(id.clone());
                id
            }
        };
        self.take_back(&id, cx);
        let Some(job) = self.job_mut(&id) else {
            return false;
        };
        if job.is_parked() {
            job.title = title_from(&title);
        }
        // Whoever wrote a label has already said what it is about.
        job.named |= labelled && job.turns.is_empty();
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
                // Stopped and gone on with while the notes were looked for.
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

    /// `more` is what the agent reads when it goes on with an answer.
    fn start_answer(&mut self, key: AnswerKey, more: Option<String>, cx: &mut Context<Self>) {
        let Some(answer) = self
            .answer_mut(&key)
            .filter(|a| a.status == AnswerStatus::Running)
        else {
            return;
        };
        let (provider, model) = (answer.provider, answer.model.clone());
        let checked = self.checked_by(&key);
        let writer = self.writer_beside(&key).map(|a| a.provider);
        if checked.is_some_and(|a| a.status == AnswerStatus::Running) {
            self.to_check.insert(key, more);
            return;
        }
        let checked = checked.map(|a| (a.provider, a.told()));
        // Whoever goes on, or was left out of a newer question, no longer waits for its limit.
        let beside: Vec<_> = self
            .job(&key.0)
            .and_then(|job| job.turns.get(key.1))
            .map(|turn| turn.answers.iter().map(|a| a.provider).collect())
            .unwrap_or_default();
        self.end_rests(|w| w.job == key.0 && (w.agent == provider || !beside.contains(&w.agent)));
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
            // Asked once more: what was added on the way belongs to the question.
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
        let system = match crate::store::rules(self.backend.store.root()) {
            Some(rules) => to_model::with_rules(&rules, &system),
            None => system,
        };
        let (system, prompt) = match crate::store::manners(self.backend.store.root()) {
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
            session: job.sessions.get(&provider).map(|s| s.id.clone()),
            system,
            files,
            prompt,
            folder: self.folder_of(job),
            reads: writer.is_some(),
            patience: self.settings.patience(),
        };
        // Every agent of this question is started before the note goes.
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
        // Said before the agent had even started.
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

    /// The one that may change things, for an answer that only reads.
    fn writer_beside(&self, key: &AnswerKey) -> Option<&Answer> {
        let answers = &self.job(&key.0)?.turns.get(key.1)?.answers;
        answers.get(key.2).filter(|a| a.reads)?;
        answers.iter().find(|a| !a.reads)
    }

    /// The answer that this one looks at.
    fn checked_by(&self, key: &AnswerKey) -> Option<&Answer> {
        let answers = &self.job(&key.0)?.turns.get(key.1)?.answers;
        answers.get(key.2).filter(|a| a.checks)?;
        self.writer_beside(key)
    }

    /// Starts the checks that waited for this answer, unless it left nothing to check.
    fn let_check(&mut self, done: &AnswerKey, cx: &mut Context<Self>) {
        let Some(turn) = self.job(&done.0).and_then(|job| job.turns.get(done.1)) else {
            return;
        };
        let Some(answer) = turn.answers.get(done.2).filter(|a| !a.reads) else {
            return;
        };
        let ready =
            answer.status == AnswerStatus::Done && crate::figure::choices(&answer.text).is_empty();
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

    /// A stopped run may still speak after the same answer has gone on with a new one.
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
            match event {
                Event::Text(text) => {
                    answer.text.push_str(&text);
                    added = true;
                }
                Event::Step {
                    id,
                    tool,
                    what,
                    detail,
                } => {
                    let at = answer.text.len();
                    answer.steps.push(Step {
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
                        // All it printed went to a file, whose end is known already.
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
                Event::Done => answer.status = AnswerStatus::Done,
                Event::Failed(error) => {
                    answer.status = AnswerStatus::Failed;
                    answer.error = Some(error);
                    lost_session = true;
                }
                // The session is still good, it only met its limit.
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
        match limited.filter(|_| self.settings.go_on_at_reset) {
            Some(Some(resets)) => self.rest_until(&key.0, provider, resets, cx),
            Some(None) => self.rest_when_known(key, provider, cx),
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
        // Zero means nobody has looked at the limits yet.
        if self.limits_read_at > 0 {
            self.read_limits(LIMITS_APART, cx);
        }
        if self.send_queue(&key.0, cx) {
            return;
        }
        let rests = self.watches.iter().any(|w| w.limit && w.job == key.0);
        if let Some(job) = self.job_mut(&key.0).filter(|j| !j.is_running()) {
            job.updated_at = now_millis();
            // Alone and resting, it needs nothing from the user.
            let rests = rests && job.turns.last().is_some_and(|t| t.answers.len() == 1);
            job.unread = !rests;
            let text = match job.waiting() {
                _ if rests => to_user::job_rests(&job.title),
                Some(Waiting::Failed) => to_user::job_failed(&job.title),
                _ => to_user::job_finished(&job.title),
            };
            self.notify_user(Some(&key.0), &text, cx);
            self.tell_of(&key.0, cx);
            self.cheer(cx);
        }
        self.save_job(&key.0, cx);
        self.name_job(&key.0, cx);
        if self.selected.as_ref() == Some(&key.0) {
            self.mark_seen(cx);
        }
    }

    /// Gives a job a title that says what it is about, from the agent it already talks to.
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
        let model = match provider {
            Provider::Claude => "haiku".into(),
            _ => self.settings.model(provider),
        };
        let agents = self.backend.agents.clone();
        let work = follow::name(agents, provider, model, talk);
        let work = self.backend.runtime.spawn(work);
        let id = id.to_string();
        self.being_named.insert(id.clone());
        cx.spawn(async move |this, cx| {
            let name = work.await.map_err(Into::into).flatten();
            this.update(cx, |this, cx| {
                this.being_named.remove(&id);
                // Without a name the job keeps its first words, and the next message tries again.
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

    /// Asks what the user said meanwhile, once nobody is answering any more.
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

    /// Goes on with the last answers, or with one agent's, instead of opening a new question.
    fn go_on(
        &mut self,
        id: &str,
        agent: Option<Provider>,
        steps: Vec<Step>,
        prompt: String,
        cx: &mut Context<Self>,
    ) -> bool {
        self.take_back(id, cx);
        let models = Provider::ALL.map(|p| (p, self.settings.model(p)));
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
            let model = models.iter().find(|(p, _)| *p == answer.provider);
            answer.model = model.map(|(_, m)| m.clone()).unwrap_or_default();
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
                // What the agent has not seen yet goes along.
                let seen = job.sessions.get(&provider).map_or(0, |s| s.turns);
                let prompt = match seen >= job.turns.len() {
                    true if cut.is_empty() => job.beside(provider) + &prompt,
                    true => format!("{}{cut}\n\n{prompt}", job.beside(provider)),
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

    /// Claude and Gemini hear it while they work; for ChatGPT it waits until the answer ends.
    fn say_meanwhile(&mut self, prompt: String, cx: &mut Context<Self>) {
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

    /// Whether the agent at work can be spoken to: not ChatGPT, and nobody beside it.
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
        let Some(id) = self.selected.clone() else {
            return;
        };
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
        self.send_queue(&id, cx);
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
        self.take_back(&key.0, cx);
        let model = self.settings.model(provider);
        // The old session already holds this question, so the agent starts over.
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
                ..Answer::running(provider, model)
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

    /// `by` writes one answer out of the latest answers of `authors`.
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
        let event_id = format!("masa-{}-{}-{}", key.0, key.1, key.2);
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

    pub fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_models(cx);
        let page = cx.new(|cx| {
            SettingsPage::new(
                self.settings.clone(),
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
                SettingsEvent::GoOnAtReset(on) => {
                    this.settings.go_on_at_reset = *on;
                    this.save_settings(cx);
                    if !on {
                        this.end_rests(|_| true);
                    }
                }
                SettingsEvent::Model(provider, model) => {
                    this.set_model(*provider, model.clone(), cx);
                }
                SettingsEvent::Vault(vault) => {
                    this.set_vault(vault.clone(), cx);
                }
                SettingsEvent::Permit(permit, yes) => this.allow_for_good(permit, *yes, cx),
                SettingsEvent::InstallVault => this.install_vault(cx),
                SettingsEvent::SignIn(name, url) => this.sign_in(name.clone(), url.clone(), cx),
                SettingsEvent::Close => {
                    let selected = this.selected.clone();
                    this.select(selected, window, cx);
                }
            });
        self.settings_page = Some((page, subscription));
        self.notice = None;
        cx.notify();
    }

    /// Brings what is on screen in line with an answer that has grown.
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

    /// While text is being written the key stays with the text box.
    fn go_to_end(&mut self, cx: &mut Context<Self>) {
        if self.selected.is_none() || !self.arrows_are_free(cx) {
            cx.propagate();
            return;
        }
        self.places.values_mut().for_each(Place::go_to_end);
        cx.notify();
    }

    fn toggle_steps(&mut self, steps: (AnswerKey, usize, bool), cx: &mut Context<Self>) {
        let (job, turn, answer) = &steps.0;
        let answer = self
            .job(job)
            .and_then(|job| job.turns.get(*turn)?.answers.get(*answer));
        let running = answer.is_some_and(|a| a.status == AnswerStatus::Running);
        if let Some(place) = self.places.get_mut(&steps.0) {
            let most = place.scroll.max_offset().y;
            let at_end = most + place.scroll.offset().y <= px(view::AT_END);
            // At the end it opens upwards. Elsewhere it must not run away from under the pointer.
            place.loose = !(at_end && (running || most > px(0.)));
            place.changed = Some(Instant::now());
        }
        if !self.open_steps.remove(&steps) {
            self.open_steps.insert(steps);
        }
        cx.notify();
    }

    fn pieces(&mut self, key: &AnswerKey, cx: &mut Context<Self>) -> Vec<Piece> {
        if !self.written.contains_key(key) {
            self.written.insert(key.clone(), Vec::new());
            self.rewrite(key, cx);
        }
        self.written.get(key).cloned().unwrap_or_default()
    }
}
