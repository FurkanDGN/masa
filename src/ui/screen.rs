//! What was on the screen, kept so that the next start goes on from there.
use super::*;
use crate::store::{read_json, write_json};
use gpui_kit::component::input::Position;
use serde::{Deserialize, Serialize};

const FILE: &str = "ekran.json";
const APART: Duration = Duration::from_secs(1);
/// A start that ends sooner than this may have been ended by the work it took up.
const TRIED: Duration = Duration::from_secs(60);
const LEAVING: Duration = Duration::from_millis(150);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Screen {
    frame: Option<Frame>,
    halves: Vec<Shown>,
    right: bool,
    page: Option<Page>,
    steps: Vec<(AnswerKey, usize, bool)>,
    pictures: Vec<(DrawingKey, usize)>,
    stage: Option<DrawingKey>,
    talk: Vec<(bool, String)>,
    offers: Vec<Offer>,
    talk_open: bool,
    talk_text: String,
    taken_up: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Frame {
    display: Option<String>,
    full: bool,
    at: (f32, f32),
    size: (f32, f32),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Shown {
    area: String,
    chat: Option<String>,
    text: String,
    folder: Option<PathBuf>,
    project: Option<String>,
    picks: Option<Picks>,
    crew: Option<team::Crew>,
    tab: Option<desk::Group>,
    turn: Option<usize>,
    card: Option<usize>,
    whole_prompt: bool,
    /// Turn, answer and how far it is scrolled.
    places: Vec<(usize, usize, f32)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Page {
    Settings(settings::Tab),
    Notes(Option<String>),
}

impl Screen {
    pub fn load(root: &Path) -> Self {
        read_json(&root.join(FILE)).unwrap_or_default()
    }

    /// Where the window was, if that place still exists.
    pub fn window(&self, cx: &App) -> Option<(WindowBounds, DisplayId)> {
        let frame = self.frame.as_ref()?;
        let known = |display: &Rc<dyn PlatformDisplay>| {
            let id = display.uuid().ok().map(|id| id.to_string());
            id.is_some() && id == frame.display
        };
        let display = cx.displays().into_iter().find(known)?;
        let room = display.bounds().size;
        let high = px(frame.size.1).min(room.height);
        let wide = px(frame.size.0).min(room.width);
        let left = px(frame.at.0).clamp(px(0.), room.width - wide);
        let top = px(frame.at.1).clamp(px(0.), room.height - high);
        let bounds = Bounds::new(point(left, top), size(wide, high));
        let bounds = match frame.full {
            true => WindowBounds::Fullscreen(bounds),
            false => WindowBounds::Windowed(bounds),
        };
        Some((bounds, display.id()))
    }
}

impl Frame {
    fn of(window: &Window, before: Option<&Self>, cx: &App) -> Self {
        let bounds = window.window_bounds();
        let full = matches!(bounds, WindowBounds::Fullscreen(_));
        if let Some(before) = before.filter(|_| full) {
            return Self {
                full,
                ..before.clone()
            };
        }
        let at = bounds.get_bounds().origin;
        // A window is opened with the size of its content, without the title bar.
        let size = window.viewport_size();
        let display = window.display(cx).and_then(|display| display.uuid().ok());
        Self {
            display: display.map(|id| id.to_string()),
            full,
            at: (at.x.into(), at.y.into()),
            size: (size.width.into(), size.height.into()),
        }
    }
}

impl Workspace {
    /// Shows what was on the screen and goes on with the work that was cut.
    pub fn come_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let screen = Screen::load(self.backend.store.root());
        for half in &screen.halves {
            if let Some(job) = half.chat.as_ref().and_then(|id| self.job_mut(id)) {
                job.draft = half.text.clone();
            }
        }
        self.take_up(&screen.taken_up, cx);
        self.show_again(screen.clone(), window, cx);
        self.screen = screen;
        let started = Instant::now();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(APART).await;
                let kept = this.update_in(cx, |this, window, cx| {
                    if started.elapsed() > TRIED {
                        this.taken_up.clear();
                    }
                    this.keep_screen(Some(window), cx)
                });
                if kept.is_err() {
                    return;
                }
            }
        })
        .detach();
        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |this, cx| this.leave(Some(window), cx))
                .ok();
            true
        });
        // The window is no longer at hand by then.
        let quits = cx.on_app_quit(|this, cx| {
            this.leave(None, cx);
            async {}
        });
        self._subscriptions.push(quits);
    }

    fn show_again(&mut self, mut screen: Screen, window: &mut Window, cx: &mut Context<Self>) {
        let right = screen.right;
        match (self.is_split(), screen.halves.len()) {
            (true, 2) => {
                let last = screen.halves.pop();
                let first = screen.halves.pop();
                self.show_half(first.unwrap_or_default(), window, cx);
                self.in_other(|this| this.show_half(last.unwrap_or_default(), window, cx));
            }
            (false, 1) => {
                let half = screen.halves.pop();
                self.show_half(half.unwrap_or_default(), window, cx);
            }
            _ => {}
        }
        self.open_steps.extend(screen.steps);
        self.pictures.extend(screen.pictures);
        self.stage = screen.stage.filter(|key| self.drawing(key).is_some());
        self.remember_talk(screen.talk, screen.offers, cx);
        self.talk_open = screen.talk_open;
        self.talk_box.update(cx, |state, cx| {
            state.set_value(screen.talk_text, window, cx)
        });
        if right && self.is_split() {
            self.turn_to_other(cx);
        }
        match screen.page {
            Some(Page::Settings(tab)) => {
                self.open_settings(window, cx);
                if let Some((page, _)) = &self.settings_page {
                    page.update(cx, |page, cx| page.show_tab(tab, cx));
                }
            }
            Some(Page::Notes(note)) => self.open_notes(note, window, cx),
            None => {}
        }
        self.mark_seen(cx);
        cx.notify();
    }

    fn show_half(&mut self, half: Shown, window: &mut Window, cx: &mut Context<Self>) {
        let area = self.shelf.areas.iter().position(|a| a.id == half.area);
        self.shelf.area = area.unwrap_or(self.shelf.area);
        let here = |job: &&Job| job.trashed_at.is_none();
        let chat = half.chat.filter(|id| self.job(id).filter(here).is_some());
        let chat = chat.filter(|id| self.fetch_archived(id, cx));
        self.selected = chat.clone();
        match &chat {
            Some(id) => {
                let turns = self.job(id).map_or(0, |job| job.turns.len());
                self.viewing = half.turn.filter(|turn| *turn < turns);
                self.open_card = half.card;
                self.whole_prompt = half.whole_prompt;
                for (turn, answer, top) in half.places {
                    let place = self.places.entry((id.clone(), turn, answer)).or_default();
                    (place.loose, place.back) = (true, Some((px(top), None)));
                }
            }
            None => {
                self.new_draft = half.text.clone();
                self.new_in = half.project.filter(|id| self.shelf.find(id).is_some());
                self.new_folder = half.folder.filter(|folder| folder.is_dir());
                (self.new_picks, self.crew) = (half.picks, half.crew);
                self.start_in_area_unless_chosen();
            }
        }
        self.desk_tab.set(half.tab);
        let draft = self.selected_job().map(|job| job.draft.clone());
        let draft = draft.unwrap_or(half.text);
        let (text, files) = attach::split(&draft);
        let text = text.to_string();
        let last = text.rsplit('\n').next().unwrap_or_default();
        let end = Position::new(
            text.matches('\n').count() as u32,
            last.encode_utf16().count() as u32,
        );
        self.attached = files;
        self.composer.update(cx, |state, cx| {
            state.set_value(text, window, cx);
            state.set_cursor_position(end, window, cx)
        });
    }

    fn start_in_area_unless_chosen(&mut self) {
        if self.new_folder.is_none() {
            self.start_in_area();
        }
    }

    fn half_now(&self, cx: &App) -> Shown {
        let chat = self.selected.clone().filter(|id| self.job(id).is_some());
        let mut places: Vec<_> = self.places.iter().collect();
        places.retain(|(key, place)| place.loose && Some(&key.0) == chat.as_ref());
        let places = places.into_iter().map(|(key, place)| {
            let top = match place.back {
                Some((top, _)) => top,
                None => place.scroll.offset().y,
            };
            (key.1, key.2, top.into())
        });
        let mut places: Vec<_> = places.collect();
        places.sort_by_key(|place| (place.0, place.1));
        let new = chat.is_none();
        Shown {
            area: self.shelf.current().id.clone(),
            text: self.typed(cx),
            folder: self.new_folder.clone().filter(|_| new),
            project: self.new_in.clone().filter(|_| new),
            picks: self.new_picks.clone().filter(|_| new),
            crew: self.crew,
            tab: self.desk_tab.get(),
            turn: self.viewing,
            card: self.open_card,
            whole_prompt: self.whole_prompt,
            places,
            chat,
        }
    }

    fn screen_now(&mut self, window: Option<&Window>, cx: &App) -> Screen {
        let mut halves = vec![self.half_now(cx)];
        if let Some(other) = self.in_other(|this| this.half_now(cx)) {
            halves.insert(usize::from(!self.right), other);
        }
        let shown = |id: &String| halves.iter().any(|half| half.chat.as_ref() == Some(id));
        let steps = self.open_steps.iter().filter(|key| shown(&key.0.0));
        let mut steps: Vec<_> = steps.cloned().collect();
        steps.sort();
        let pictures = self.pictures.iter().filter(|(key, _)| shown(&key.0.0));
        let mut pictures: Vec<_> = pictures.map(|(key, at)| (key.clone(), *at)).collect();
        pictures.sort();
        let settings = self.settings_page.as_ref();
        let settings = settings.map(|(page, _)| Page::Settings(page.read(cx).tab()));
        let notes = self.notes_page.as_ref();
        let notes = notes.map(|(page, _)| {
            let note = page.read(cx).opened().map(|note| note.event_id.clone());
            Page::Notes(note)
        });
        let (talk, offers) = self.talk_now();
        Screen {
            frame: match window {
                Some(window) => Some(Frame::of(window, self.screen.frame.as_ref(), cx)),
                None => self.screen.frame.clone(),
            },
            right: self.is_on_the_right(),
            page: settings.or(notes),
            steps,
            pictures,
            stage: self.stage.clone(),
            talk,
            offers,
            talk_open: self.talk_open,
            talk_text: self.talk_box.read(cx).value().to_string(),
            taken_up: self.taken_up.clone(),
            halves,
        }
    }

    pub fn keep_screen(&mut self, window: Option<&Window>, cx: &App) {
        let now = self.screen_now(window, cx);
        if now != self.screen && write_json(&self.backend.store.root().join(FILE), &now).is_ok() {
            self.screen = now;
        }
    }

    /// Ends the agents; their chats stay marked as running, so the next start goes on with them.
    pub fn leave(&mut self, window: Option<&Window>, cx: &mut Context<Self>) {
        self.taken_up.clear();
        self.keep_screen(window, cx);
        let running: Vec<_> = self.running.drain().collect();
        for (key, run) in &running {
            run.task.abort();
            self.save_job(&key.0, cx);
        }
        let since = Instant::now();
        let ended = || running.iter().all(|(_, run)| run.task.is_finished());
        while !ended() && since.elapsed() < LEAVING {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Goes on with the answers that were cut when the app was closed.
    fn take_up(&mut self, tried: &[String], cx: &mut Context<Self>) {
        let cut = self.jobs.iter().filter(|job| job.was_cut());
        let cut: Vec<_> = cut.map(|job| job.id.clone()).collect();
        for id in cut {
            let goes_on = !tried.contains(&id) && self.may_take_up(&id);
            let agents = self.job(&id).map(Job::cut_agents).unwrap_or_default();
            let agents: Vec<_> = agents.into_iter().filter(|p| self.has_agent(*p)).collect();
            let Some(job) = self.job_mut(&id) else {
                continue;
            };
            if !goes_on || agents.is_empty() {
                job.take_back_queue();
                continue;
            }
            let said = std::mem::take(&mut job.queue);
            let woke = Step {
                tool: Some(Tool::Other),
                ..Step::said(0, to_user::OPENED_AGAIN.into())
            };
            let steps = said.iter().map(|text| Step::said(0, text.clone()));
            let steps: Vec<_> = [woke].into_iter().chain(steps).collect();
            let prompt = match said.is_empty() {
                true => to_model::OPENED_AGAIN.to_string(),
                false => format!(
                    "{}\n\n{}",
                    to_model::OPENED_AGAIN_SAID,
                    attach::merge(&said)
                ),
            };
            self.taken_up.push(id.clone());
            for agent in agents {
                self.go_on(&id, Some(agent), steps.clone(), prompt.clone(), cx);
            }
        }
    }

    /// An agent that worked for a chat is called again by that chat, if it is still needed.
    fn may_take_up(&self, id: &str) -> bool {
        let Some(job) = self.job(id).filter(|job| job.trashed_at.is_none()) else {
            return false;
        };
        let Some(under) = &job.under else {
            return true;
        };
        let swarm = self.job(&under.job).filter(|job| job.trashed_at.is_none());
        let swarm = swarm.and_then(|job| job.swarm.as_ref());
        swarm.is_some_and(|swarm| swarm.ends_at > now_millis())
    }
}
