//! `masa kapi`: the MCP server given to every agent.
use crate::permits::Permit;
use crate::texts::{to_model, to_user};
use crate::{
    agents::{Group, search_path},
    alarm::{self, Alarm},
    approval::{self, Errand, Question, Task},
    behind::{self, Outcome},
    board::{Act, Board, Post},
    catalog::{self, Catalog, Server},
    guard, icons, live, login,
    mcp::{Connection, Tool},
    model::{Job, Provider},
    scan,
    store::{Settings, Store},
    talk::Talk,
    trace,
    watch::{self, Watch},
};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
    signal::unix::{SignalKind, signal},
    task::JoinSet,
};

const OUTPUT: usize = 8000;
const LISTEN: Duration = Duration::from_secs(10);
const LONGEST_LISTEN: Duration = Duration::from_secs(10 * 60);
const LOOK: Duration = Duration::from_millis(250);
const LEARN: Duration = Duration::from_secs(40);
const COMMAND: Duration = Duration::from_secs(20 * 60);
const READING: [&str; 11] = [
    "git fetch",
    "git ls-remote",
    "gh pr view",
    "gh pr list",
    "gh pr diff",
    "gh pr checks",
    "gh issue view",
    "gh issue list",
    "gh run view",
    "gh run list",
    "gh repo view",
];
const CLUSTER: [&str; 34] = [
    "pod",
    "pods",
    "po",
    "deploy",
    "deployment",
    "deployments",
    "events",
    "event",
    "ev",
    "svc",
    "service",
    "services",
    "node",
    "nodes",
    "no",
    "ingress",
    "ingresses",
    "ing",
    "pvc",
    "pv",
    "endpoints",
    "ep",
    "hpa",
    "job",
    "jobs",
    "cronjob",
    "cronjobs",
    "sts",
    "statefulset",
    "statefulsets",
    "ds",
    "daemonsets",
    "rs",
    "applications",
];

pub struct Door {
    root: PathBuf,
    folder: PathBuf,
    job: String,
    agent: String,
    pub reads: bool,
    open: Mutex<HashMap<String, Slot>>,
    left: Mutex<Vec<Group>>,
    pub patience: Option<u64>,
    /// May give work to sub-agents.
    pub leads: bool,
    pub seat: Option<Seat>,
    talks: Mutex<HashMap<u64, Arc<Talk>>>,
    behind: Mutex<JoinSet<()>>,
}

/// The place of an agent in a swarm.
pub struct Seat {
    pub board: Board,
    pub name: String,
}

type Began = OnceLock<Instant>;

type Slot = Arc<tokio::sync::Mutex<Option<Connection>>>;

impl Door {
    pub fn new(root: PathBuf, folder: PathBuf, job: String, agent: String) -> Self {
        Self {
            root,
            folder,
            job,
            agent,
            reads: false,
            open: Default::default(),
            left: Default::default(),
            patience: None,
            leads: false,
            seat: None,
            talks: Default::default(),
            behind: Default::default(),
        }
    }

    pub fn from_env() -> Result<Self> {
        let var = |name: &str| std::env::var(name).unwrap_or_default();
        let mut door = Self::new(
            crate::store::Store::default_root()?,
            var("MASA_FOLDER").into(),
            var("MASA_JOB"),
            var("MASA_AGENT"),
        );
        door.reads = var("MASA_READS") == "1";
        door.patience = var("MASA_PATIENCE").parse().ok();
        door.leads = var("MASA_LEADS") == "1";
        let swarm = var("MASA_SWARM");
        door.seat = (!swarm.is_empty()).then(|| Seat {
            board: Board::of(&door.root, &swarm),
            name: var("MASA_NAME"),
        });
        Ok(door)
    }

    pub async fn serve(self) -> Result<()> {
        let door = Arc::new(self);
        let mut lines = BufReader::new(tokio::io::stdin()).lines();
        let mut out = tokio::io::stdout();
        let mut end = signal(SignalKind::terminate())?;
        let mut working = JoinSet::new();
        loop {
            let line = tokio::select! {
                line = lines.next_line() => line?,
                Some(reply) = working.join_next() => {
                    let reply: Value = reply?;
                    out.write_all(format!("{reply}\n").as_bytes()).await?;
                    out.flush().await?;
                    continue;
                }
                _ = end.recv() => None,
            };
            let Some(line) = line else {
                break;
            };
            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if message["id"].is_null() || message["method"].is_null() {
                continue;
            }
            let door = door.clone();
            working.spawn(async move {
                let result = door.reply(&message).await;
                json!({ "jsonrpc": "2.0", "id": message["id"], "result": result })
            });
        }
        working.shutdown().await;
        let mut behind = std::mem::take(&mut *door.behind.lock().unwrap());
        behind.shutdown().await;
        Ok(())
    }

    async fn reply(self: &Arc<Self>, message: &Value) -> Value {
        let params = &message["params"];
        match message["method"].as_str() {
            Some("initialize") => json!({
                "protocolVersion": params["protocolVersion"],
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "masa", "version": env!("CARGO_PKG_VERSION") },
            }),
            Some("tools/list") => self.tools(),
            Some("tools/call") => {
                let name = params["name"].as_str().unwrap_or_default();
                if name == "izin" {
                    let answer = self.allow(&params["arguments"]).await.to_string();
                    return json!({ "content": [{ "type": "text", "text": answer }] });
                }
                let input = &params["arguments"];
                let result = match name {
                    "calistir" | "cagir" | "ajan"
                        if input["soruyor"] != true && self.agent != Provider::Chatgpt.name() =>
                    {
                        self.call_or_leave(name, input).await
                    }
                    _ => self.call(name, input).await,
                };
                let failed = result.is_err();
                let mut text = result.unwrap_or_else(|error| format!("{error:#}"));
                text.push_str(&self.board_news(name));
                json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
            }
            _ => json!({}),
        }
    }

    async fn allow(&self, asked: &Value) -> Value {
        let input = &asked["input"];
        let field = |name: &str| input[name].as_str().map(String::from);
        let tool = asked["tool_name"].as_str().unwrap_or_default();
        let (reason, action) = match tool {
            "Read" => (to_user::WANTS_TO_READ, field("file_path")),
            "Edit" | "Write" => (to_user::WANTS_TO_WRITE, field("file_path")),
            _ => (to_user::WANTS_MORE, field("command")),
        };
        let reason = field("description").unwrap_or_else(|| reason.into());
        let action = action.unwrap_or_else(|| format!("{tool} {input}"));
        let permit = match tool {
            "Read" => Permit::Read(action.clone()),
            "Edit" | "Write" => Permit::Write(action.clone()),
            _ => Permit::Command(action.clone()),
        };
        let answer = match tool {
            "Read" => self.ask(reason, action, permit).await,
            _ => self.permit(reason, action, permit).await,
        };
        match answer {
            Ok(()) => json!({ "behavior": "allow", "updatedInput": input }),
            Err(error) => json!({ "behavior": "deny", "message": error.to_string() }),
        }
    }

    pub async fn call(&self, tool: &str, input: &Value) -> Result<String> {
        self.work(tool, input, &Began::new()).await
    }

    pub async fn call_or_leave(self: &Arc<Self>, tool: &str, input: &Value) -> Result<String> {
        let asked = SystemTime::now();
        let began = Arc::new(Began::new());
        let mut work = JoinSet::new();
        let tool_leaves = tool == "ajan";
        let (door, tool, input, begins) =
            (self.clone(), tool.to_string(), input.clone(), began.clone());
        work.spawn(async move { door.work(&tool, &input, &begins).await });
        loop {
            tokio::select! {
                Some(done) = work.join_next() => return done?,
                _ = tokio::time::sleep(LOOK) => {}
            }
            let Some(began) = began.get() else {
                continue;
            };
            let long = self
                .patience
                .is_some_and(|s| began.elapsed().as_secs() >= s);
            if long || tool_leaves || behind::is_way_wanted(&self.root, &self.job, asked) {
                break;
            }
        }
        let (id, root) = (stamp(), self.root.clone());
        self.behind.lock().unwrap().spawn(async move {
            let done = work.join_next().await;
            let done = done.map(|done| done.map_err(Into::into).flatten());
            let done = done.unwrap_or_else(|| bail!(to_model::NO_COMMAND));
            let failed = done.is_err();
            let text = done.unwrap_or_else(|error| format!("{error:#}"));
            behind::put(&root, id, &Outcome { text, failed }).ok();
        });
        Ok(match tool_leaves {
            true => to_model::sub_agents_started(id),
            false => to_model::moved_behind(id),
        })
    }

    async fn give_work(&self, input: &Value, began: &Began) -> Result<String> {
        let tasks = match &input["isler"] {
            Value::String(raw) => serde_json::from_str(raw),
            tasks => serde_json::from_value(tasks.clone()),
        };
        let tasks: Vec<Task> = tasks.context(to_model::SUB_AGENTS_HOW)?;
        if tasks.is_empty() || tasks.iter().any(|task| task.text.trim().is_empty()) {
            bail!(to_model::SUB_AGENTS_HOW);
        }
        let errand = Errand {
            job: self.job.clone(),
            agent: self.agent.clone(),
            reads: self.reads,
            tasks,
        };
        began.set(Instant::now()).ok();
        approval::send(&self.root, &errand).await
    }

    /// Tells an agent of a swarm about messages that wait on the board.
    fn board_news(&self, tool: &str) -> String {
        let seat = self.seat.as_ref().filter(|_| tool != "pano_oku");
        let waiting = seat.map_or(0, |seat| seat.board.unread(&seat.name).len());
        match waiting {
            0 => String::new(),
            count => to_model::board_waits(count),
        }
    }

    async fn use_board(&self, seat: &Seat, tool: &str, input: &Value) -> Result<String> {
        let text = |name: &str| {
            let text = input[name].as_str().map(str::trim).unwrap_or_default();
            Some(text.to_string()).filter(|text| !text.is_empty())
        };
        // Models send numbers both as numbers and as text.
        let number = |name: &str| {
            let text = text(name).map(|text| text.trim_start_matches('#').to_string());
            input[name].as_u64().or_else(|| text?.parse().ok())
        };
        match tool {
            "pano_yaz" => {
                let post = Post {
                    from: seat.name.clone(),
                    to: text("kime"),
                    answers: number("yanit"),
                    asks: input["soru"] == true,
                    text: text("metin").context(to_model::POST_EMPTY)?,
                    ..Post::default()
                };
                let asks = post.asks;
                Ok(to_model::posted(seat.board.post(post)?, asks))
            }
            "gorev" => {
                let what = text("is");
                let (act, no) = match (text("yap").as_deref(), number("no")) {
                    (Some("al"), Some(no)) => (Act::Take, no),
                    (Some("bitir"), Some(no)) => (Act::Finish, no),
                    (Some("birak"), Some(no)) => (Act::Leave, no),
                    (Some("ekle"), _) if what.is_some() => (Act::Add, 0),
                    _ => bail!(to_model::WORK_HOW),
                };
                let what = what.unwrap_or_default();
                let no = seat.board.work(&seat.name, act, no, &what)?;
                Ok(to_model::work_told(act, no))
            }
            _ => {
                let wait = number("saniye").unwrap_or_default();
                let wait = Duration::from_secs(wait).min(LONGEST_LISTEN);
                let since = Instant::now();
                loop {
                    let news = seat.board.take_unread(&seat.name)?;
                    if !news.is_empty() {
                        return self.fit(to_model::board(&news));
                    }
                    if since.elapsed() >= wait {
                        return Ok(to_model::BOARD_QUIET.into());
                    }
                    tokio::time::sleep(LOOK * 2).await;
                }
            }
        }
    }

    fn tools(&self) -> Value {
        let mut tools = tools(self.agent == Provider::Claude.name());
        let more = match (&self.seat, self.leads) {
            (Some(_), _) => board_tools(),
            (None, true) => vec![leading_tool(), suggesting_tool()],
            (None, false) => vec![],
        };
        if let Some(list) = tools["tools"].as_array_mut() {
            list.extend(more);
        }
        tools
    }

    async fn work(&self, tool: &str, input: &Value, began: &Began) -> Result<String> {
        let text = |name: &str| input[name].as_str().unwrap_or_default().trim().to_string();
        match tool {
            "bul" => Ok(Catalog::load(&self.root).search(&text("ne"))),
            "ac" => self.open(&text("isim")).await,
            "cagir" => {
                let input = match &input["girdi"] {
                    Value::Null => json!({}),
                    Value::String(raw) => {
                        serde_json::from_str(raw).context(to_model::INPUT_NOT_JSON)?
                    }
                    other => other.clone(),
                };
                let text = self
                    .use_tool(&text("sunucu"), &text("arac"), input, text("neden"), began)
                    .await?;
                self.fit(text)
            }
            "calistir" if input["soruyor"] == true => {
                let command = text("komut");
                self.may_run(&command, text("neden")).await?;
                began.set(Instant::now()).ok();
                let talk = Arc::new(Talk::start(&command, &self.folder)?);
                let id = stamp();
                self.talks.lock().unwrap().insert(id, talk.clone());
                self.listen(id, &talk, LISTEN).await
            }
            "yaz" => {
                let id = text("no").parse().unwrap_or_default();
                let talk = self.talks.lock().unwrap().get(&id).cloned();
                let talk = talk.context(to_model::NO_TALK)?;
                let said = text("metin");
                if !said.is_empty() {
                    let action = format!("{} ← {said}", talk.command);
                    let permit = Permit::Command(action.clone());
                    self.permit(to_user::WANTS_TO_ANSWER.into(), action, permit)
                        .await?;
                    talk.say(&said)?;
                }
                let wait = input["saniye"].as_u64().map(Duration::from_secs);
                let wait = wait.unwrap_or(LISTEN).min(LONGEST_LISTEN);
                self.listen(id, &talk, wait).await
            }
            "calistir" => {
                let text = self.run(&text("komut"), text("neden"), began).await?;
                self.fit(text)
            }
            "izle" => self.watch(input).await,
            "ajan" if self.leads => self.give_work(input, began).await,
            "swarm_oner" if self.leads => match text("hedef").len() {
                0 => bail!(to_model::SWARM_NEEDS_GOAL),
                GOAL.. => bail!(to_model::SWARM_GOAL_LONG),
                _ => Ok(to_model::SWARM_SUGGESTED.into()),
            },
            "pano_yaz" | "pano_oku" | "gorev" if self.seat.is_some() => {
                let seat = self.seat.as_ref().context(to_model::NO_COMMAND)?;
                self.use_board(seat, tool, input).await
            }
            _ => bail!(to_model::no_such_tool(tool)),
        }
    }

    async fn watch(&self, input: &Value) -> Result<String> {
        let text = |name: &str| {
            let text = input[name].as_str().map(str::trim).unwrap_or_default();
            Some(text.to_string()).filter(|text| !text.is_empty())
        };
        if let Some(id) = text("bitir") {
            let mine = watch::all(&self.root).into_iter();
            let mine = mine.filter(|w| w.job == self.job).any(|w| w.id == id);
            if !mine {
                bail!(to_model::NO_WATCHES);
            }
            watch::end(&self.root, &id);
            return Ok(to_model::WATCH_ENDED.into());
        }
        let agent = Provider::ALL.into_iter().find(|p| p.name() == self.agent);
        let agent = agent.filter(|_| !self.job.is_empty() && self.job != "takip");
        let mut watch = Watch {
            id: stamp().to_string(),
            job: self.job.clone(),
            agent: agent.context(to_model::WATCH_NOT_HERE)?,
            reason: text("neden").unwrap_or_default(),
            folder: self.folder.clone(),
            command: text("komut"),
            every: input["aralik"].as_u64(),
            at: text("saat"),
            repeat: input["tekrar"] == true,
            due: 0,
            limit: false,
            started: false,
            found: None,
        };
        watch.plan()?;
        if let Some(command) = &watch.command {
            self.refuse_scan(command)?;
        }
        if let Some(command) = watch.command.clone().filter(|c| !only_reads(c)) {
            self.permit(
                watch.reason.clone(),
                command.clone(),
                Permit::Command(command),
            )
            .await?;
        }
        let mut first = None;
        if watch.command.is_some() && watch.every.is_some() {
            let (code, output) = watch.look().await;
            match code {
                0 if !watch.repeat => return Ok(to_model::watch_already(&output)),
                124 | 126 | 127 => bail!(to_model::watch_not_working(code, &output)),
                _ => first = Some((code, output)),
            }
        }
        watch.add(&self.root)?;
        let first = first
            .as_ref()
            .map(|(code, output)| (*code, output.as_str()));
        Ok(to_model::watch_set(&watch.id, first))
    }

    async fn open(&self, name: &str) -> Result<String> {
        let mut catalog = Catalog::load(&self.root);
        if name == "alarmlar" {
            let alarms = alarm::known(&self.root);
            let lines: Vec<_> = alarms.iter().map(Alarm::line).collect();
            return Ok(match lines.is_empty() {
                true => to_model::NO_ALARMS.into(),
                false => lines.join("\n"),
            });
        }
        if name == "izlemeler" {
            let mine = watch::all(&self.root).into_iter();
            let lines: Vec<_> = mine
                .filter(|w| w.job == self.job)
                .map(|w| to_model::watch_line(&w.id, &w.reason, &w.command.unwrap_or_default()))
                .collect();
            return Ok(match lines.is_empty() {
                true => to_model::NO_WATCHES.into(),
                false => lines.join("\n"),
            });
        }
        if let Some(word) = name.strip_prefix("isler/") {
            return self.find_jobs(word);
        }
        if let Some(id) = name.strip_prefix("is/") {
            return self.read_job(id);
        }
        if name == "mcp-ekle" {
            let file = self.root.join("mcp.json");
            return Ok(to_model::adding_servers(&file.display()));
        }
        if name == "cizim" {
            return Ok(to_model::DRAWING_GUIDE.into());
        }
        if let Some(word) = name.strip_prefix("simge") {
            return Ok(icons::search(word.trim_start_matches(['/', ' ', ':'])));
        }
        if name == "kurallar" {
            return catalog.rules().context(to_model::NO_RULES);
        }
        if let Some(text) = catalog.open_skill(name) {
            return Ok(text);
        }
        let (server, tool) = match name.split_once('/') {
            Some((server, tool)) => (server, Some(tool)),
            None => (name, None),
        };
        let tools = self.ask_tools(&catalog, server).await?;
        catalog.save_tools(server, tools.clone()).ok();
        match tool {
            Some(tool) => {
                let tool = tools.iter().find(|t| t.name == tool);
                let tool = tool.with_context(|| to_model::not_found(name))?;
                Ok(to_model::tool_details(
                    &tool.name,
                    &tool.description,
                    &tool.input,
                ))
            }
            None => {
                let names: Vec<_> = tools.iter().map(|t| t.name.as_str()).collect();
                Ok(to_model::tools_of(server, &names.join(", ")))
            }
        }
    }

    fn find_jobs(&self, word: &str) -> Result<String> {
        let (jobs, _) = Store::open(self.root.clone())?.jobs()?;
        let word = catalog::fold(word.trim());
        let in_title = |job: &Job| catalog::fold(&job.title).contains(&word);
        let in_talk = |job: &Job| {
            let mut turns = job.turns.iter();
            turns.any(|turn| {
                let answers = turn.answers.iter().map(|a| a.text.as_str());
                let mut texts = std::iter::once(turn.prompt.as_str()).chain(answers);
                texts.any(|text| catalog::fold(text).contains(&word))
            })
        };
        let mut found: Vec<_> = jobs
            .iter()
            .filter(|j| j.is_listed() && (in_title(j) || in_talk(j)))
            .collect();
        found.sort_by_key(|j| (!in_title(j), std::cmp::Reverse(j.updated_at)));
        let now = crate::model::now_millis();
        let lines = found.into_iter().take(30).map(|j| {
            let ago = to_user::ago(now.saturating_sub(j.updated_at));
            format!("{} | {} | {ago}", j.id, j.title)
        });
        let lines = lines.collect::<Vec<_>>().join("\n");
        Ok(match lines.is_empty() {
            true => to_model::NO_SUCH_JOB.into(),
            false => lines,
        })
    }

    fn read_job(&self, id: &str) -> Result<String> {
        let store = Store::open(self.root.clone())?;
        let (jobs, _) = store.jobs()?;
        let job = jobs.into_iter().find(|j| j.id == id);
        let mut job = job.context(to_model::NO_SUCH_JOB)?;
        if job.archived {
            job = store.archived_job(id)?;
        }
        let mut parts = vec![job.title.clone()];
        if job.is_parked() {
            parts.push(to_model::put_aside(&job.draft));
        }
        for turn in job.turns.iter().skip(job.turns.len().saturating_sub(4)) {
            parts.push(to_model::question(&turn.prompt));
            let answers = turn.answers.iter().filter(|a| !a.text.is_empty());
            parts.extend(answers.map(|a| to_model::answer(a.provider, &a.words())));
        }
        self.fit(parts.join("\n\n"))
    }

    fn slot(&self, server: &str) -> Slot {
        let mut open = self.open.lock().unwrap();
        open.entry(server.into()).or_default().clone()
    }

    async fn connection<'a>(
        &self,
        slot: &'a mut Option<Connection>,
        catalog: &Catalog,
        name: &str,
    ) -> Result<&'a mut Connection> {
        if slot.is_none() {
            let server = catalog.servers.get(name);
            let server = server.with_context(|| to_model::nothing_named(name))?;
            *slot = Some(connect(&self.root, name, server).await?);
        } else if let Some(open) = slot.as_mut().filter(|open| open.is_remote())
            && let Some(token) = login::token(&self.root, name).await?
        {
            open.sign(&token);
        }
        slot.as_mut().context(to_model::NOT_CONNECTED)
    }

    async fn ask_tools(&self, catalog: &Catalog, server: &str) -> Result<Vec<Tool>> {
        let slot = self.slot(server);
        let mut slot = slot.lock().await;
        let connection = self.connection(&mut slot, catalog, server).await?;
        let tools = connection.tools().await;
        if !connection.is_sound() {
            *slot = None;
        }
        tools
    }

    async fn use_tool(
        &self,
        server: &str,
        tool: &str,
        input: Value,
        reason: String,
        began: &Began,
    ) -> Result<String> {
        if let Some(why) = scan::stops_input(&input, &self.settings()) {
            bail!(why);
        }
        let mut catalog = Catalog::load(&self.root);
        if !catalog.tools.contains_key(server) {
            let tools = self.ask_tools(&catalog, server).await?;
            catalog.save_tools(server, tools).ok();
        }
        let known = catalog.tools[server].iter().find(|t| t.name == tool);
        let known = known.with_context(|| to_model::not_in_server(server, tool))?;
        if !known.read_only {
            self.permit(
                reason,
                format!("{server}/{tool} {input}"),
                Permit::Tool(format!("{server}/{tool}")),
            )
            .await?;
        }
        began.set(Instant::now()).ok();
        let slot = self.slot(server);
        let mut slot = slot.lock().await;
        let connection = self.connection(&mut slot, &catalog, server).await?;
        let result = connection.call(tool, input).await;
        if !connection.is_sound() {
            *slot = None;
        }
        result
    }

    async fn listen(&self, id: u64, talk: &Talk, wait: Duration) -> Result<String> {
        let asked = SystemTime::now();
        let way = || behind::is_way_wanted(&self.root, &self.job, asked);
        let (output, code) = talk.listen(wait, way).await;
        if code.is_some() {
            self.talks.lock().unwrap().remove(&id);
        }
        self.fit(to_model::talks(id, &output, code))
    }

    fn settings(&self) -> Settings {
        Settings::at(&self.root)
    }

    fn refuse_scan(&self, command: &str) -> Result<()> {
        let why = scan::stops(command, &self.folder, &self.settings());
        match why.or_else(|| guard::stops(&self.root, command)) {
            Some(why) => bail!(why),
            None => Ok(()),
        }
    }

    async fn may_run(&self, command: &str, reason: String) -> Result<()> {
        if command.is_empty() {
            bail!(to_model::NO_COMMAND);
        }
        self.refuse_scan(command)?;
        if !only_reads(command) {
            self.permit(reason, command.into(), Permit::Command(command.into()))
                .await?;
        }
        Ok(())
    }

    async fn run(&self, command: &str, reason: String, began: &Began) -> Result<String> {
        self.may_run(command, reason).await?;
        began.set(Instant::now()).ok();
        let traced = trace::wrap(command).map(|script| format!("exec 2>&1\n{script}"));
        let line = live::tell_own(traced.as_deref().unwrap_or(command), command);
        let child = crate::start(
            Command::new("/bin/zsh")
                .args(trace::ZSH)
                .arg(line)
                .env("MASA_KABUK", "1")
                .current_dir(&self.folder)
                .env("PATH", search_path())
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .process_group(0)
                .kill_on_drop(true),
        )?;
        let group = child.id().map(|id| Group(id as i32));
        let output = tokio::time::timeout(COMMAND, child.wait_with_output())
            .await
            .context(to_model::COMMAND_TOO_LONG)??;
        if let Some(group) = group.filter(Group::is_alive) {
            self.left.lock().unwrap().push(group);
        }
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&output.stderr));
        if !output.status.success() {
            text.push_str(&to_model::exit_code(output.status.code().unwrap_or(-1)));
        }
        Ok(text)
    }

    async fn permit(&self, reason: String, action: String, permit: Permit) -> Result<()> {
        if self.reads {
            bail!(to_model::ONLY_READS);
        }
        self.ask(reason, action, permit).await
    }

    async fn ask(&self, reason: String, action: String, permit: Permit) -> Result<()> {
        let question = Question {
            job: self.job.clone(),
            agent: self.agent.clone(),
            reason,
            action,
            permit,
        };
        if !approval::ask(&self.root, &question).await {
            bail!(to_model::REFUSED);
        }
        Ok(())
    }

    fn fit(&self, text: String) -> Result<String> {
        let length = text.chars().count();
        if length <= OUTPUT {
            return Ok(text);
        }
        let folder = self.root.join("ciktilar");
        std::fs::create_dir_all(&folder)?;
        let file = folder.join(format!("{}.txt", stamp()));
        std::fs::write(&file, &text)?;
        let head: String = text.chars().take(OUTPUT / 2).collect();
        let tail: String = text.chars().skip(length - OUTPUT / 2).collect();
        Ok(to_model::cut(
            &head,
            length - OUTPUT,
            &file.display(),
            &tail,
        ))
    }
}

pub(crate) fn stamp() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = crate::model::now_millis();
    let next = |last: u64| Some(now.max(last + 1));
    let last = LAST.try_update(Ordering::Relaxed, Ordering::Relaxed, next);
    now.max(last.unwrap_or_default() + 1)
}

async fn connect(root: &Path, name: &str, server: &Server) -> Result<Connection> {
    let mut server = server.clone();
    if server.url.is_some()
        && let Some(token) = login::token(root, name).await?
    {
        server.sign(&token);
    }
    Connection::open(&server).await
}

pub async fn learn_tools(root: &Path) -> Result<()> {
    let mut catalog = Catalog::load(root);
    let mut asked = tokio::task::JoinSet::new();
    for (name, server) in catalog.servers.clone() {
        let root = root.to_path_buf();
        asked.spawn(async move {
            let tools = async { connect(&root, &name, &server).await?.tools().await };
            let tools = tokio::time::timeout(LEARN, tools).await;
            (name, tools.context(to_user::SERVER_TOO_SLOW).flatten())
        });
    }
    while let Some(answer) = asked.join_next().await {
        match answer? {
            (name, Ok(tools)) => {
                println!("{}", to_user::tools_learned(&name, tools.len()));
                catalog.save_tools(&name, tools)?;
            }
            (name, Err(error)) => println!("{name}: {error:#}"),
        }
    }
    Ok(())
}

fn only_reads(command: &str) -> bool {
    let plain = !command.contains([
        ';', '|', '&', '<', '>', '$', '`', '\n', '(', '"', '\'', '\\',
    ]);
    // Some options make read-only git commands run other programs.
    let git_option = command.starts_with("git ") && command.contains(" -");
    if !plain || git_option || command.contains("ext::") {
        return false;
    }
    reads_cluster(command)
        || READING.iter().any(|allowed| {
            command
                .strip_prefix(allowed)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        })
}

/// Unknown options are rejected: some write, change the server or start programs.
fn reads_cluster(command: &str) -> bool {
    let mut words = command.split_whitespace();
    if words.next() != Some("kubectl") {
        return false;
    }
    let mut plain = Vec::new();
    while let Some(word) = words.next() {
        let (name, value) = match word.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (word, None),
        };
        match name {
            "--context" | "-n" | "--namespace" | "-l" | "--selector" | "-o" | "--output"
            | "--tail" | "--since" | "-c" | "--container" | "--sort-by" | "--request-timeout"
            | "--field-selector" | "--limit-bytes" => {
                if value.is_none() && words.next().is_none() {
                    return false;
                }
            }
            "--kubeconfig" => {
                let file = value.or_else(|| words.next()).unwrap_or_default();
                let known = dirs::home_dir().map(|h| h.join(".kube").display().to_string());
                let name = known
                    .and_then(|folder| {
                        Some(file.strip_prefix(&folder)?.strip_prefix('/')?.to_string())
                    })
                    .or_else(|| Some(file.strip_prefix("~/.kube/")?.to_string()));
                if name.is_none_or(|name| name.is_empty() || name.contains('/')) {
                    return false;
                }
            }
            "-A" | "--all-namespaces" | "--previous" | "-p" | "--timestamps" | "--show-labels"
            | "--no-headers" | "--all-containers" | "--prefix" | "--containers" => {}
            _ if word.starts_with('-') => return false,
            _ => plain.push(word),
        }
    }
    let harmless = |kinds: &str| {
        let mut kinds = kinds.split(',');
        kinds.all(|kind| CLUSTER.contains(&kind.split('/').next().unwrap_or_default()))
    };
    match plain.as_slice() {
        ["logs", _, ..] => true,
        ["top", "pod" | "pods" | "node" | "nodes", ..] => true,
        ["get" | "describe", kinds, names @ ..] => {
            harmless(kinds) && !names.iter().any(|name| name.contains('/'))
        }
        _ => false,
    }
}

/// A longer goal would be cut in the kept step.
const GOAL: usize = 3000;

fn text_field(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn tool(name: &str, description: &str, fields: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": { "type": "object", "properties": fields, "required": required },
    })
}

fn leading_tool() -> Value {
    let task = json!({
        "type": "object",
        "properties": {
            "ad": text_field(to_model::SUB_AGENT_NAME),
            "gorev": text_field(to_model::SUB_AGENT_TASK),
            "kim": {
                "type": "string",
                "enum": Provider::ALL.map(Provider::name),
                "description": to_model::SUB_AGENT_WHO,
            },
        },
        "required": ["ad", "gorev"],
    });
    let fields = json!({ "isler": { "type": "array", "items": task } });
    tool("ajan", to_model::SUB_AGENTS, fields, &["isler"])
}

fn suggesting_tool() -> Value {
    let number = |description: &str| json!({ "type": "integer", "description": description });
    let fields = json!({
        "hedef": text_field(to_model::SWARM_GOAL),
        "claude": number(to_model::SWARM_COUNT),
        "chatgpt": number(to_model::SWARM_COUNT),
        "gemini": number(to_model::SWARM_COUNT),
        "dakika": number(to_model::SWARM_MINUTES),
    });
    tool("swarm_oner", to_model::SUGGEST_SWARM, fields, &["hedef"])
}

fn board_tools() -> Vec<Value> {
    let number = |description: &str| json!({ "type": "integer", "description": description });
    vec![
        tool(
            "pano_yaz",
            to_model::POST,
            json!({
                "metin": text_field(to_model::POST_TEXT),
                "kime": text_field(to_model::POST_TO),
                "yanit": number(to_model::POST_ANSWERS),
                "soru": { "type": "boolean", "description": to_model::POST_ASKS },
            }),
            &["metin"],
        ),
        tool(
            "pano_oku",
            to_model::READ_BOARD,
            json!({ "saniye": number(to_model::READ_BOARD_WAIT) }),
            &[],
        ),
        tool(
            "gorev",
            to_model::WORK,
            json!({
                "yap": { "type": "string", "enum": ["ekle", "al", "bitir", "birak"] },
                "is": text_field(to_model::WORK_WHAT),
                "no": number(to_model::WORK_NO),
            }),
            &["yap"],
        ),
    ]
}

/// `izin` is called by the claude CLI, not by the model.
fn tools(asks: bool) -> Value {
    let text = text_field;
    let mut tools = vec![
        tool(
            "bul",
            to_model::FIND,
            json!({ "ne": text(to_model::FIND_WHAT) }),
            &["ne"],
        ),
        tool(
            "ac",
            to_model::OPEN,
            json!({ "isim": text(to_model::OPEN_NAME) }),
            &["isim"],
        ),
        tool(
            "cagir",
            to_model::CALL,
            json!({
                "sunucu": text(to_model::CALL_SERVER),
                "arac": text(to_model::CALL_TOOL),
                "girdi": { "type": "object" },
                "neden": text(to_model::REASON),
            }),
            &["sunucu", "arac", "neden"],
        ),
        tool(
            "calistir",
            to_model::RUN,
            json!({
                "komut": text(to_model::RUN_COMMAND),
                "neden": text(to_model::REASON),
                "soruyor": { "type": "boolean", "description": to_model::RUN_TALKS },
            }),
            &["komut", "neden"],
        ),
        tool(
            "yaz",
            to_model::TYPE,
            json!({
                "no": text(to_model::TYPE_TO),
                "metin": text(to_model::TYPE_WHAT),
                "saniye": { "type": "integer", "description": to_model::TYPE_WAIT },
            }),
            &["no", "metin"],
        ),
        tool(
            "izle",
            to_model::WATCH,
            json!({
                "neden": text(to_model::REASON),
                "komut": text(to_model::WATCH_COMMAND),
                "aralik": { "type": "integer", "description": to_model::WATCH_EVERY },
                "saat": text(to_model::WATCH_AT),
                "tekrar": { "type": "boolean", "description": to_model::WATCH_REPEAT },
                "bitir": text(to_model::WATCH_END),
            }),
            &["neden"],
        ),
    ];
    if asks {
        let fields = json!({ "tool_name": { "type": "string" }, "input": { "type": "object" } });
        tools.push(tool(
            "izin",
            to_model::PERMISSION,
            fields,
            &["tool_name", "input"],
        ));
    }
    json!({ "tools": tools })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_reading_commands_skip_the_question() {
        assert!(only_reads("kubectl logs web-0 -n prod"));
        assert!(only_reads("git fetch"));
        for command in [
            "kubectl --kubeconfig ~/.kube/ornek.yaml --context ornek -n prod get pods -o wide",
            "kubectl --context=ornek get events -A --sort-by=.lastTimestamp",
            "kubectl -n prod logs deploy/web --tail=100 --previous",
            "kubectl top pod -n prod",
            "kubectl get applications -n argocd",
        ] {
            assert!(only_reads(command), "{command}");
        }
        for command in [
            "kubectl get secret x",
            "kubectl delete pod x",
            "kubectl --context ornek get pods,secrets",
            "kubectl get pods pod/a secret/b",
            "kubectl get --raw /api/v1/secrets",
            "kubectl get pods --raw=/api/v1/secrets",
            "kubectl --kubeconfig /tmp/kotu.yaml get pods",
            "kubectl --kubeconfig ~/.kube/../x get pods",
            "kubectl exec web-0 -- ls",
            "kubectl logs web-0 --server=http://x",
            "git push",
            "git fetch && git push",
            "git fetch --upload-pack=/tmp/x origin",
            "gh pr view 1 | sh",
            "gh pr viewer",
            "kubectl logs $(rm x)",
        ] {
            assert!(!only_reads(command), "{command}");
        }
    }

    #[test]
    fn the_door_stays_small() {
        assert!(tools(false).to_string().len() < 3300);
        assert!(leading_tool().to_string().len() < 900);
        assert!(suggesting_tool().to_string().len() < 1000);
    }
}
