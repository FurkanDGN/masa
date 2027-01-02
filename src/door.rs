//! `masa kapi`: the one MCP server every agent starts with. A few small tools stand in for
//! hundreds, and everything that leaves the project folder passes the user first.
use crate::permits::Permit;
use crate::texts::{to_model, to_user};
use crate::{
    agents::{Group, search_path},
    alarm::{self, Alarm},
    approval::{self, Question},
    behind::{self, Outcome},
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
/// How long a command that asks questions may stay silent; and the most an agent can ask for.
const LISTEN: Duration = Duration::from_secs(10);
const LONGEST_LISTEN: Duration = Duration::from_secs(10 * 60);
const LOOK: Duration = Duration::from_millis(250);
const LEARN: Duration = Duration::from_secs(40);
const COMMAND: Duration = Duration::from_secs(20 * 60);
/// These only read, so they run without asking.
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
/// Cluster objects that hold no secrets.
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
    /// Another agent does the work; this one may only look.
    pub reads: bool,
    open: Mutex<HashMap<String, Slot>>,
    /// What commands left running; it ends together with the door.
    left: Mutex<Vec<Group>>,
    /// Seconds after which Claude no longer waits for a command.
    pub patience: Option<u64>,
    /// Commands that ask questions, by the number the agent answers to.
    talks: Mutex<HashMap<u64, Arc<Talk>>>,
    /// Commands that went to the background.
    behind: Mutex<JoinSet<()>>,
}

/// When the work itself started, after the user's yes.
type Began = OnceLock<Instant>;

/// Calls to one server wait for each other, calls to different ones do not.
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
        Ok(door)
    }

    /// Answers side by side, so a long command does not hold up the rest.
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
            Some("tools/list") => tools(self.agent == Provider::Claude.name()),
            Some("tools/call") => {
                let name = params["name"].as_str().unwrap_or_default();
                if name == "izin" {
                    let answer = self.allow(&params["arguments"]).await.to_string();
                    return json!({ "content": [{ "type": "text", "text": answer }] });
                }
                let input = &params["arguments"];
                let result = match name {
                    "calistir" | "cagir"
                        if input["soruyor"] != true && self.agent != Provider::Chatgpt.name() =>
                    {
                        self.call_or_leave(name, input).await
                    }
                    _ => self.call(name, input).await,
                };
                let failed = result.is_err();
                let text = result.unwrap_or_else(|error| format!("{error:#}"));
                json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
            }
            _ => json!({}),
        }
    }

    /// Claude's own tools ask here when they reach outside the folder.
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

    /// Like `call`, but a long one goes on behind; its result comes back through Masa.
    pub async fn call_or_leave(self: &Arc<Self>, tool: &str, input: &Value) -> Result<String> {
        let asked = SystemTime::now();
        let began = Arc::new(Began::new());
        let mut work = JoinSet::new();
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
            if long || behind::is_way_wanted(&self.root, &self.job, asked) {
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
        Ok(to_model::moved_behind(id))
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
            .filter(|j| j.trashed_at.is_none() && (in_title(j) || in_talk(j)))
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

    /// The end of a job: its last few questions with what was answered.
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
        // What goes wrong is told under the step it belongs to.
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

    /// For whatever may change something.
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

    /// Long output goes to a file; the agent sees both ends of it.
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

/// The time in milliseconds, never the same twice.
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

/// Asks every server for its tools once, so the agents can search them without starting any.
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
    // An option can turn a reading git command into one that runs a program.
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

/// A kubectl command that only looks. Unknown options fail, because some of them write, reach
/// other servers or start programs.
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

/// `izin` is for the claude program itself, the model does not call it.
fn tools(asks: bool) -> Value {
    let text = |description: &str| json!({ "type": "string", "description": description });
    let tool = |name: &str, description: &str, fields: Value, required: &[&str]| {
        json!({
            "name": name,
            "description": description,
            "inputSchema": { "type": "object", "properties": fields, "required": required },
        })
    };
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
    }
}
