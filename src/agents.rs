use crate::attach::{self, Picture};
use crate::behind::{self, Outcome};
use crate::bridge::{self, Bridge};
use crate::gemini::Talk;
use crate::limits;
use crate::live::{self, Live};
use crate::model::{Provider, Tool};
use crate::permits::Permits;
use crate::texts::{to_model, to_user};
use crate::trace;
use anyhow::{Context, Result, anyhow, bail};
use async_channel::{Receiver, Sender};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::Write as _,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines},
    process::{ChildStdin, ChildStdout, Command},
    task::JoinHandle,
};

const CODEX: &str = "/Applications/ChatGPT.app/Contents/Resources/codex-cli/bin/codex";
/// Blocked by PATH shims because Gemini's sandbox cannot disable the network.
const NETWORK_TOOLS: [&str; 6] = [
    "/usr/bin/curl",
    "/usr/bin/ssh",
    "/usr/bin/scp",
    "/usr/bin/sftp",
    "/usr/bin/nc",
    "/usr/bin/osascript",
];
const DOOR_TIMEOUT_SECS: u64 = 24 * 60 * 60;

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Text(String),
    Thought(String),
    /// A tool call that is still being written; the whole one follows as `Step`.
    Draft {
        id: String,
        tool: Tool,
        what: String,
        detail: String,
    },
    Step {
        id: String,
        tool: Tool,
        what: String,
        detail: String,
    },
    Output {
        id: String,
        text: String,
        failed: bool,
    },
    Progress {
        id: String,
        text: String,
    },
    Behind(String),
    Said(String),
    Session(String),
    /// The model that is really answering.
    Model(String),
    Done,
    Failed(String),
    Limited {
        error: String,
        resets: Option<u64>,
    },
}

impl Event {
    pub fn is_last(&self) -> bool {
        matches!(self, Self::Done | Self::Failed(_) | Self::Limited { .. })
    }
}

const LAST_WORD: Duration = Duration::from_secs(8);
const LOOK: Duration = Duration::from_millis(500);
const PEEK: Duration = Duration::from_secs(1);

#[derive(Clone, Debug)]
pub struct Request {
    pub job: String,
    pub provider: Provider,
    pub model: String,
    pub effort: String,
    pub fast: Option<String>,
    pub session: Option<String>,
    pub system: String,
    pub prompt: String,
    pub files: Vec<PathBuf>,
    pub folder: PathBuf,
    pub reads: bool,
    pub patience: Option<u32>,
    pub team: Team,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Team {
    #[default]
    Alone,
    /// May give work to sub-agents.
    Leads,
    Swarm {
        id: String,
        name: String,
    },
}

#[derive(Clone, Debug, Default)]
pub struct Agents {
    pub programs: BTreeMap<Provider, PathBuf>,
    pub root: PathBuf,
    pub door: PathBuf,
    /// Unique per run: a new run may start before the previous one is cleaned up.
    pub run: u64,
}

impl Agents {
    pub fn find(root: PathBuf) -> Self {
        let test_dir = std::env::var_os("MASA_TEST_AGENTS").filter(|_| cfg!(debug_assertions));
        let programs = Provider::ALL
            .into_iter()
            .filter_map(|p| {
                let path = match &test_dir {
                    Some(dir) => Some(Path::new(dir).join(p.program())).filter(|p| p.is_file()),
                    None => locate(p),
                };
                Some((p, path?))
            })
            .collect();
        Self {
            programs,
            root,
            door: masa_program(std::env::current_exe().ok()),
            run: 0,
        }
    }

    pub fn has(&self, provider: Provider) -> bool {
        self.programs.contains_key(&provider)
    }

    /// Symlink for `CLAUDE_CODE_SHELL_PREFIX`, which accepts no arguments.
    fn shell(&self) -> std::io::Result<PathBuf> {
        let link = self.root.join(SHELL);
        if std::fs::read_link(&link).ok().as_deref() != Some(&self.door) {
            let new = tempfile::Builder::new().tempdir_in(&self.root)?;
            let fresh = new.path().join(SHELL);
            std::os::unix::fs::symlink(&self.door, &fresh)?;
            std::fs::rename(&fresh, &link)?;
        }
        Ok(link)
    }

    /// zsh always reads `.zshenv` first.
    fn write_zshenv(&self, folder: &Path) -> Result<()> {
        let shell = self.shell()?.display().to_string().replace('\'', "'\\''");
        let script = format!(
            r#"if [[ -n $ZSH_EXECUTION_STRING && -z $MASA_KABUK && -x '{shell}' \
  && $ZSH_EXECUTION_STRING != *(shell_snapshots|__codex_snapshot)* ]]; then
  export MASA_KABUK=1
  [[ -o login ]] && export {LOGIN}=1
  exec '{shell}' "$ZSH_EXECUTION_STRING"
fi
"#
        );
        let path = folder.join(".zshenv");
        if fs::read_to_string(&path).is_ok_and(|now| now == script) {
            return Ok(());
        }
        fs::create_dir_all(folder)?;
        let mut new = tempfile::NamedTempFile::new_in(folder)?;
        new.write_all(script.as_bytes())?;
        new.persist(&path)?;
        Ok(())
    }

    fn closed_tools(&self) -> Result<PathBuf> {
        let folder = self.root.join(CLOSED);
        fs::create_dir_all(&folder)?;
        for tool in NETWORK_TOOLS {
            let name = tool.rsplit('/').next().unwrap_or(tool);
            let said = to_model::closed_here(name);
            let script = format!("#!/bin/sh\ncat >&2 <<'SON'\n{said}\nSON\nexit 126\n");
            let path = folder.join(name);
            if fs::read_to_string(&path).is_ok_and(|now| now == script) {
                continue;
            }
            let mut new = tempfile::NamedTempFile::new_in(&folder)?;
            new.write_all(script.as_bytes())?;
            fs::set_permissions(new.path(), fs::Permissions::from_mode(0o755))?;
            new.persist(&path)?;
        }
        Ok(folder)
    }

    fn gemini_home(&self, job: &str) -> PathBuf {
        self.root.join("gemini").join(job)
    }

    fn printed(&self, request: &Request) -> PathBuf {
        let temp = std::env::temp_dir();
        let temp = temp.canonicalize().unwrap_or(temp);
        temp.join("masa-canli")
            .join(format!("{}-{}", self.run, request.provider.name()))
    }

    /// Unix socket paths are limited to 104 bytes on macOS.
    fn socket_path(&self) -> PathBuf {
        behind::folder(&self.root).join(format!("{}.sock", self.run))
    }

    fn door_env(&self, request: &Request) -> Value {
        let (swarm, name) = match &request.team {
            Team::Swarm { id, name } => (id.as_str(), name.as_str()),
            _ => ("", ""),
        };
        json!({
            live::FOLDER: self.printed(request),
            "MASA_HOME": self.root,
            "MASA_JOB": request.job,
            "MASA_AGENT": request.provider.name(),
            "MASA_FOLDER": request.folder,
            "MASA_READS": if request.reads { "1" } else { "" },
            "MASA_LEADS": if request.team == Team::Leads { "1" } else { "" },
            "MASA_SWARM": swarm,
            "MASA_NAME": name,
            "MASA_PATIENCE": request.patience.map(|s| s.to_string()).unwrap_or_default(),
        })
    }

    fn command(&self, request: &Request, pictures: &[Picture]) -> Result<Command> {
        let program = self
            .programs
            .get(&request.provider)
            .with_context(|| to_user::not_on_this_mac(request.provider.name()))?;
        let mut command = match request.provider {
            Provider::Claude => self.claude(program, request),
            Provider::Chatgpt => {
                let folder = self.root.join(LEAD);
                self.write_zshenv(&folder)?;
                // Codex writes a shell snapshot outside the workspace.
                for name in [".zprofile", ".zshrc"] {
                    let own = format!("[[ -r ~/{name} ]] && . ~/{name}\n");
                    fs::write(folder.join(name), own)?;
                }
                let mut command = self.codex(program, request, pictures);
                command.env("ZDOTDIR", folder);
                command
            }
            Provider::Gemini => self.agy(program, request)?,
        };
        let path = match request.provider {
            Provider::Gemini => format!("{}:{}", self.closed_tools()?.display(), search_path()),
            _ => search_path(),
        };
        command
            .current_dir(&request.folder)
            .env_remove("MASA_KABUK")
            .env("PATH", path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .kill_on_drop(true);
        Ok(command)
    }

    fn claude(&self, program: &Path, request: &Request) -> Command {
        let door = json!({ "mcpServers": { "masa": {
            "type": "stdio",
            "command": self.door,
            "args": ["kapi"],
            "env": self.door_env(request),
        }}});
        let open = ["skills", "ciktilar", "ekler"].map(|name| self.root.join(name).join("**"));
        let readable = open.iter().chain(&request.files);
        let readable: Vec<_> = readable
            .map(|p| format!("Read(/{})", p.display()))
            .collect();
        let permits = Permits::load(&self.root);
        let locked: Vec<_> = request
            .reads
            .then_some(&request.folder)
            .into_iter()
            .collect();
        let tools = match request.reads {
            true => "Bash,Read,WebSearch,WebFetch",
            false => "Bash,Read,Edit,Write,WebSearch,WebFetch",
        };
        let settings = json!({
            "permissions": {
                "allow": readable,
                "deny": ["Bash(rm:*)", "Bash(git clean:*)"],
            },
            "sandbox": {
                "enabled": true,
                "autoAllowBashIfSandboxed": true,
                "allowUnsandboxedCommands": false,
                "filesystem": { "denyWrite": locked, "allowWrite": [self.printed(request)] },
                // Otherwise Claude prompts on stdin and the command hangs.
                "network": { "allowedDomains": permits.sites(), "strictAllowlist": true },
            },
            "showThinkingSummaries": true,
        });
        let mut command = Command::new(program);
        command
            .args(["-p", "--output-format", "stream-json", "--verbose"])
            .args(["--input-format", "stream-json", "--replay-user-messages"])
            .args(["--include-partial-messages", "--strict-mcp-config"])
            .args(["--disable-slash-commands", "--setting-sources", "project"])
            .args(["--tools", tools])
            .args(["--allowedTools", "mcp__masa,WebSearch,WebFetch"])
            .args(["--permission-mode", "acceptEdits"])
            .args(["--permission-prompt-tool", "mcp__masa__izin"])
            .arg("--add-dir")
            .arg(self.root.join("takip"))
            .args(["--mcp-config", &door.to_string()])
            .args(["--settings", &settings.to_string()])
            .args(["--system-prompt", &request.system])
            .env("MCP_TOOL_TIMEOUT", (DOOR_TIMEOUT_SECS * 1000).to_string());
        if let Ok(shell) = self.shell() {
            command.env("CLAUDE_CODE_SHELL_PREFIX", shell);
        }
        if let Some(seconds) = request.patience {
            let after = (u64::from(seconds) * 1000).to_string();
            command.env("CLAUDE_CODE_AUTO_BACKGROUND_TIMEOUT_MS", after);
        }
        if !request.model.is_empty() {
            command.args(["--model", &request.model]);
        }
        if !request.effort.is_empty() {
            command.args(["--effort", &request.effort]);
        }
        if let Some(session) = &request.session {
            command.args(["--resume", session]);
        }
        command
    }

    fn codex(&self, program: &Path, request: &Request, pictures: &[Picture]) -> Command {
        let mut command = Command::new(program);
        command.arg("exec");
        match &request.session {
            Some(_) => command.arg("resume"),
            None => command.arg("--no-subagents"),
        };
        command
            .args(["--json", "--skip-git-repo-check"])
            .args(["--disable", "apps", "--disable", "plugins"])
            .args(["--web-search", "live"]);
        if let Some(tier) = &request.fast {
            // `exec resume` does not know --service-tier.
            command.args(["-c", &format!("service_tier={}", json!(tier))]);
        }
        let sandbox = match request.reads {
            true => "read-only",
            false => "workspace-write",
        };
        let env = self.door_env(request);
        let env = env.as_object().into_iter().flatten();
        let env: Vec<_> = env.map(|(k, v)| format!("{k} = {v}")).collect();
        for setting in [
            format!("sandbox_mode={}", json!(sandbox)),
            format!(
                "sandbox_workspace_write.writable_roots={}",
                json!([self.printed(request)])
            ),
            "approval_policy=\"never\"".into(),
            "project_doc_max_bytes=0".into(),
            "model_reasoning_summary=\"detailed\"".into(),
            "hide_agent_reasoning=false".into(),
            format!("developer_instructions={}", json!(request.system)),
            format!("mcp_servers.masa.command={}", json!(self.door)),
            "mcp_servers.masa.args=[\"kapi\"]".into(),
            "mcp_servers.masa.default_tools_approval_mode=\"approve\"".into(),
            format!("mcp_servers.masa.tool_timeout_sec={DOOR_TIMEOUT_SECS}"),
            format!("mcp_servers.masa.env={{ {} }}", env.join(", ")),
        ] {
            command.args(["-c", &setting]);
        }
        if !request.model.is_empty() {
            command.args(["-m", &request.model]);
        }
        if !request.effort.is_empty() {
            let effort = format!("model_reasoning_effort={}", json!(request.effort));
            command.args(["-c", &effort]);
        }
        if let Some(session) = &request.session {
            command.arg(session);
        }
        for picture in pictures {
            command.arg(format!("--image={}", picture.file.display()));
        }
        command.arg("-");
        command
    }

    /// Separate home so that the user's own MCP servers are not loaded.
    fn agy(&self, program: &Path, request: &Request) -> Result<Command> {
        let home = self.gemini_home(&request.job);
        let own = home.join(".gemini/antigravity-cli");
        let config = home.join(".gemini/config");
        fs::create_dir_all(&own)?;
        fs::create_dir_all(&config)?;
        self.write_zshenv(&home)?;
        let real = dirs::home_dir()
            .context(to_user::HOME_NOT_FOUND)?
            .join(".gemini/antigravity-cli/antigravity-oauth-token");
        let link = own.join("antigravity-oauth-token");
        if fs::symlink_metadata(&link).is_err() {
            std::os::unix::fs::symlink(real, &link)?;
        }
        let settings = json!({
            "toolPermission": "always-proceed",
            "artifactReviewPolicy": "always-proceed",
            "showTips": false,
        });
        fs::write(own.join("settings.json"), settings.to_string())?;
        let door = json!({ "mcpServers": { "masa": {
            "command": self.door,
            "args": ["kapi"],
            "env": { bridge::WAY: self.socket_path() },
        }}});
        fs::write(config.join("mcp_config.json"), door.to_string())?;

        let quoted = |path: &Path| json!(path.canonicalize().unwrap_or(path.into())).to_string();
        let mut profile = String::from("(version 1)(allow default)(deny file-write*)");
        profile.push_str(
            "(allow file-write* (subpath \"/dev\") (subpath \"/private/tmp\") \
             (subpath \"/private/var/folders\"))",
        );
        // Last matching rule wins; Gemini's home may be inside the workspace.
        let rule = if request.reads { "deny" } else { "allow" };
        profile.push_str(&format!(
            "({rule} file-write* (subpath {}))(allow file-write* (subpath {}) (literal {}))",
            quoted(&request.folder),
            quoted(&home),
            quoted(&link),
        ));
        for tool in NETWORK_TOOLS {
            profile.push_str(&format!("(deny process-exec (literal {tool:?}))"));
        }
        let mut command = Command::new("/usr/bin/sandbox-exec");
        command
            .args(["-p", &profile])
            .arg(program)
            .arg("acp")
            .env("HOME", &home)
            // Without a keychain in this home macOS offers to reset the user's keychain.
            .env("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1");
        Ok(command)
    }
}

struct Emptied(PathBuf);

impl Drop for Emptied {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

pub struct Group(pub i32);

impl Group {
    pub fn is_alive(&self) -> bool {
        // SAFETY: signal 0 only asks whether the group is there.
        unsafe { libc::kill(-self.0, 0) == 0 }
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        // SAFETY: signals only the process group created for this agent.
        unsafe { libc::kill(-self.0, libc::SIGTERM) };
    }
}

pub async fn run(
    agents: Agents,
    request: Request,
    asides: Receiver<String>,
    events: Sender<Event>,
) {
    if let Err(error) = stream(&agents, &request, &asides, &events).await {
        let error = format!("{error:#}");
        let event = match limits::ran_out(&error) {
            true => Event::Limited {
                error,
                resets: None,
            },
            false => Event::Failed(error),
        };
        events.send(event).await.ok();
    }
}

/// Claude reads stdin only between tool calls, so the running command is moved to the background.
fn make_way() -> String {
    let request = json!({ "subtype": "background_tasks" });
    let line = json!({ "type": "control_request", "request_id": "arkaya", "request": request });
    format!("{line}\n")
}

fn message(text: &str, pictures: &[Picture]) -> String {
    let mut content = vec![json!({ "type": "text", "text": text })];
    for picture in pictures {
        if let Ok(bytes) = fs::read(&picture.file) {
            let data = BASE64_STANDARD.encode(bytes);
            let source = json!({ "type": "base64", "media_type": picture.kind, "data": data });
            content.push(json!({ "type": "image", "source": source }));
        }
    }
    let message = json!({ "type": "user", "message": { "role": "user", "content": content } });
    format!("{message}\n")
}

async fn stream(
    agents: &Agents,
    request: &Request,
    asides: &Receiver<String>,
    events: &Sender<Event>,
) -> Result<()> {
    let agents = &Agents {
        run: crate::door::stamp(),
        ..agents.clone()
    };
    fs::create_dir_all(&request.folder)
        .with_context(|| to_user::folder_not_opened(&request.folder))?;
    let pictures = attach::pictures(&agents.root, &request.files).await;
    let printed = agents.printed(request);
    fs::create_dir_all(&printed)?;
    let _emptied = Emptied(printed.clone());
    let _bridge = match request.provider {
        Provider::Gemini => Some(Bridge::open(
            agents.socket_path(),
            agents.door.clone(),
            agents.door_env(request),
            request.folder.clone(),
        )?),
        _ => None,
    };
    let mut command = agents.command(request, &pictures)?;
    command.env(live::FOLDER, &printed);
    let mut child =
        crate::start(&mut command).with_context(|| to_user::agent_not_started(request.provider))?;
    let _group = child.id().map(|id| Group(id as i32));
    let mut stdin = child.stdin.take().context(to_user::NO_INPUT)?;
    let mut hears = match request.provider {
        Provider::Claude => {
            stdin
                .write_all(message(&request.prompt, &pictures).as_bytes())
                .await?;
            stdin.flush().await?;
            Some(stdin)
        }
        Provider::Chatgpt => {
            stdin.write_all(request.prompt.as_bytes()).await?;
            drop(stdin);
            None
        }
        Provider::Gemini => Some(stdin),
    };
    let mut stderr = child.stderr.take().context(to_user::NO_ERROR_OUTPUT)?;
    let complaint = tokio::spawn(async move {
        let mut text = Vec::new();
        stderr.read_to_end(&mut text).await.ok();
        String::from_utf8_lossy(&text).trim().to_string()
    });
    let mut lines = BufReader::new(child.stdout.take().context(to_user::NO_OUTPUT)?).lines();
    if let (Provider::Gemini, Some(stdin)) = (request.provider, &mut hears) {
        if talk(agents, request, stdin, &mut lines, asides, events).await? {
            return Ok(());
        }
        bail!(closed_early(request.provider, complaint).await);
    }
    let mut reader = Reader::new(request.provider);
    let mut live = Live::new(&request.folder, agents.printed(request));
    let mut peek = tokio::time::interval(PEEK);
    let mut unread: Vec<String> = Vec::new();
    let mut told: Vec<String> = Vec::new();
    let mut look = tokio::time::interval(LOOK);
    loop {
        let line = tokio::select! {
            line = lines.next_line() => line?,
            _ = tokio::time::sleep(LAST_WORD), if reader.owes && unread.is_empty() && told.is_empty() => {
                events.send(Event::Done).await.ok();
                return Ok(());
            }
            _ = peek.tick(), if !live.is_idle() => {
                for event in live.look() {
                    events.send(event).await.ok();
                }
                continue;
            }
            _ = look.tick(), if !reader.doors.is_empty() => {
                for (id, outcome) in reader.finished(&agents.root) {
                    let news = to_model::finished_behind(id, &outcome.text);
                    if let Some(stdin) = &mut hears {
                        stdin.write_all(message(&news, &[]).as_bytes()).await?;
                        stdin.flush().await?;
                        told.push(news);
                    }
                    if let Some(step) = reader.doors.remove(&id) {
                        reader.behind.remove(&step);
                        let text = clip(&outcome.text);
                        let output = Event::Output { id: step, text, failed: outcome.failed };
                        events.send(output).await.ok();
                    }
                }
                continue;
            }
            Ok(aside) = asides.recv(), if hears.is_some() => {
                if let Some(stdin) = &mut hears {
                    let pictures = attach::pictures(&agents.root, &attach::split(&aside).1).await;
                    behind::make_way(&agents.root, &request.job).ok();
                    stdin.write_all(make_way().as_bytes()).await?;
                    stdin.write_all(message(&aside, &pictures).as_bytes()).await?;
                    stdin.flush().await?;
                    unread.push(aside.trim().into());
                }
                continue;
            }
        };
        let Some(line) = line else {
            break;
        };
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        for event in reader.read(&value) {
            live.hear(&event);
            if let Event::Said(text) = &event {
                if let Some(ix) = told.iter().position(|news| news.trim() == text.trim()) {
                    told.remove(ix);
                    (reader.news, reader.owes) = (false, false);
                    continue;
                }
                // Claude also echoes its own notes as user messages.
                let Some(ix) = unread.iter().position(|said| said == text.trim()) else {
                    continue;
                };
                unread.remove(ix);
            }
            if event == Event::Done && !(unread.is_empty() && told.is_empty()) {
                continue;
            }
            let last = event.is_last();
            events
                .send(event)
                .await
                .map_err(|_| anyhow!(to_user::WINDOW_CLOSED))?;
            if last {
                return Ok(());
            }
        }
    }
    bail!(closed_early(request.provider, complaint).await)
}

async fn closed_early(provider: Provider, complaint: JoinHandle<String>) -> String {
    let complaint = complaint.await.unwrap_or_default();
    let tail: Vec<char> = complaint.chars().rev().take(400).collect();
    let tail: String = tail.into_iter().rev().collect();
    to_user::agent_closed_early(provider, &tail)
}

async fn talk(
    agents: &Agents,
    request: &Request,
    stdin: &mut ChildStdin,
    lines: &mut Lines<BufReader<ChildStdout>>,
    asides: &Receiver<String>,
    events: &Sender<Event>,
) -> Result<bool> {
    let mut talk = Talk::new(&request.folder, request.session.as_deref(), &request.model);
    let prompt = match request.session {
        Some(_) => request.prompt.clone(),
        None => format!("{}\n\n{}", request.system, request.prompt),
    };
    talk.say(&prompt, None);
    let mut live = Live::new(&request.folder, agents.printed(request));
    let mut peek = tokio::time::interval(PEEK);
    let mut look = tokio::time::interval(LOOK);
    loop {
        for line in std::mem::take(&mut talk.outbox) {
            stdin.write_all(line.as_bytes()).await?;
        }
        stdin.flush().await?;
        let line = tokio::select! {
            line = lines.next_line() => line?,
            _ = peek.tick(), if !live.is_idle() => {
                for event in live.look() {
                    events.send(event).await.ok();
                }
                continue;
            }
            _ = look.tick(), if !talk.doors().is_empty() => {
                let ids: Vec<u64> = talk.doors().keys().copied().collect();
                for id in ids {
                    let Some(outcome) = behind::take(&agents.root, id) else {
                        continue;
                    };
                    talk.say(&to_model::finished_behind(id, &outcome.text), None);
                    if let Some(step) = talk.doors().remove(&id) {
                        let text = clip(&outcome.text);
                        let output = Event::Output { id: step, text, failed: outcome.failed };
                        events.send(output).await.ok();
                    }
                }
                continue;
            }
            Ok(aside) = asides.recv() => {
                behind::make_way(&agents.root, &request.job).ok();
                talk.say(&aside, Some(aside.clone()));
                continue;
            }
        };
        let Some(line) = line else {
            return Ok(false);
        };
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        for event in talk.read(&value) {
            live.hear(&event);
            if let Event::Session(session) = &event {
                let brain = agents
                    .gemini_home(&request.job)
                    .join(".gemini/antigravity-cli/brain");
                live.keeps_logs_in(brain.join(session).join(".system_generated/tasks"));
            }
            let event = match event {
                Event::Failed(error) if limits::ran_out(&error) => Event::Limited {
                    error,
                    resets: None,
                },
                event => event,
            };
            let last = event.is_last();
            events
                .send(event)
                .await
                .map_err(|_| anyhow!(to_user::WINDOW_CLOSED))?;
            if last {
                return Ok(true);
            }
        }
    }
}

pub struct Reader {
    provider: Provider,
    wrote: bool,
    step: Option<i64>,
    draft: Option<Draft>,
    asked: bool,
    tasks: HashMap<String, String>,
    behind: HashSet<String>,
    doors: HashMap<u64, String>,
    limited: Option<Option<u64>>,
    news: bool,
    owes: bool,
}

impl Reader {
    pub fn new(provider: Provider) -> Self {
        Self {
            provider,
            wrote: false,
            step: None,
            draft: None,
            asked: false,
            tasks: HashMap::new(),
            behind: HashSet::new(),
            doors: HashMap::new(),
            limited: None,
            news: false,
            owes: false,
        }
    }

    fn finished(&self, root: &Path) -> Vec<(u64, Outcome)> {
        let ids = self.doors.keys();
        ids.filter_map(|id| Some((*id, behind::take(root, *id)?)))
            .collect()
    }

    pub fn read(&mut self, line: &Value) -> Vec<Event> {
        let events = self.events(line).into_iter();
        let events = events.map(|event| match event {
            Event::Failed(error) if self.limited.is_some() || limits::ran_out(&error) => {
                Event::Limited {
                    error,
                    resets: self.limited.flatten(),
                }
            }
            event => event,
        });
        events.collect()
    }

    fn events(&mut self, line: &Value) -> Vec<Event> {
        match self.provider {
            Provider::Claude => self.claude(line),
            Provider::Chatgpt => self.codex(line),
            Provider::Gemini => vec![],
        }
    }

    fn text(&mut self, text: &str, new_part: bool) -> Vec<Event> {
        if text.is_empty() {
            return vec![];
        }
        let gap = if new_part && self.wrote { "\n\n" } else { "" };
        self.wrote = true;
        vec![Event::Text(format!("{gap}{text}"))]
    }

    fn task(&mut self, line: &Value) -> Vec<Event> {
        let task = line["task_id"].as_str().unwrap_or_default().to_string();
        let mut moved = false;
        match line["subtype"].as_str() {
            Some("task_started") => {
                let step = line["tool_use_id"].as_str().unwrap_or_default();
                self.tasks.insert(task.clone(), step.into());
                moved = line["is_backgrounded"] == true;
            }
            Some("task_updated") => moved = line["patch"]["is_backgrounded"] == true,
            Some("task_notification") => {
                let step = self.tasks.remove(&task).unwrap_or_default();
                if !self.behind.remove(&step) {
                    return vec![];
                }
                self.news = true;
                let file = line["output_file"].as_str().unwrap_or_default();
                let text = fs::read(file).unwrap_or_default();
                return vec![Event::Output {
                    id: step,
                    text: clip(&String::from_utf8_lossy(&text)),
                    failed: line["status"] != "completed",
                }];
            }
            _ => {}
        }
        match self.tasks.get(&task).filter(|_| moved) {
            Some(step) if self.behind.insert(step.clone()) => vec![Event::Behind(step.clone())],
            _ => vec![],
        }
    }

    fn claude(&mut self, line: &Value) -> Vec<Event> {
        if matches!(line["type"].as_str(), Some("assistant" | "stream_event")) {
            (self.news, self.owes) = (false, false);
        }
        match line["type"].as_str() {
            Some("system") if line["subtype"] == "init" => {
                let model = line["model"].as_str().map(|id| Event::Model(id.into()));
                let mut events = session(&line["session_id"]);
                events.extend(model);
                events
            }
            Some("system") => self.task(line),
            Some("rate_limit_event") => {
                let info = &line["rate_limit_info"];
                let turned_away = info["status"] == "rejected";
                self.limited = turned_away.then(|| info["resetsAt"].as_u64());
                vec![]
            }
            Some("stream_event") if line["parent_tool_use_id"].is_null() => {
                let event = &line["event"];
                let (block, delta) = (&event["content_block"], &event["delta"]);
                match (event["type"].as_str(), block["type"].as_str()) {
                    (Some("content_block_start"), Some("text")) => self.step = None,
                    (Some("content_block_start"), Some("tool_use")) => {
                        let draft = Draft::new(block);
                        let begun = draft.event(&json!({}));
                        self.draft = Some(draft);
                        return vec![begun];
                    }
                    (Some("content_block_stop"), _) => self.draft = None,
                    _ => {}
                }
                if let Some(more) = delta["partial_json"].as_str() {
                    let draft = self.draft.as_mut();
                    return draft.and_then(|d| d.grow(more)).into_iter().collect();
                }
                if let Some(thought) = delta["thinking"].as_str().filter(|t| !t.is_empty()) {
                    return vec![Event::Thought(thought.into())];
                }
                let text = event["delta"]["text"].as_str().unwrap_or_default();
                let first = !text.is_empty() && self.step.replace(0).is_none();
                self.text(text, first)
            }
            Some("assistant") if line["parent_tool_use_id"].is_null() => line["message"]["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|part| part["type"] == "tool_use")
                .map(|part| {
                    let id = part["id"].as_str().unwrap_or_default();
                    step(
                        id,
                        part["name"].as_str().unwrap_or_default(),
                        &part["input"],
                    )
                })
                .collect(),
            Some("user") if !line["parent_tool_use_id"].is_null() => vec![],
            Some("user") if line["isReplay"] == true => {
                let text = plain(&line["message"]["content"]);
                match std::mem::replace(&mut self.asked, true) {
                    true => vec![Event::Said(text)],
                    false => vec![],
                }
            }
            Some("user") => line["message"]["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|part| part["type"] == "tool_result")
                .filter(|part| {
                    let id = part["tool_use_id"].as_str().unwrap_or_default();
                    !self.behind.contains(id)
                })
                .map(|part| {
                    let id = part["tool_use_id"].as_str().unwrap_or_default().to_string();
                    let text = plain(&part["content"]);
                    (id, text, part["is_error"] == true)
                })
                .collect::<Vec<_>>()
                .into_iter()
                .map(|(id, text, failed)| match behind::moved(&text) {
                    Some(door) => {
                        self.doors.insert(door, id.clone());
                        self.behind.insert(id.clone());
                        Event::Behind(id)
                    }
                    None => Event::Output {
                        id,
                        text: clip(&text),
                        failed,
                    },
                })
                .collect(),
            Some("result") if line["is_error"] == true || line["subtype"] != "success" => {
                let text = line["result"].as_str().or(line["subtype"].as_str());
                vec![Event::Failed(text.unwrap_or(to_user::UNKNOWN_ERROR).into())]
            }
            Some("result") if !self.asked => vec![],
            Some("result") if !self.behind.is_empty() => vec![],
            Some("result") if self.news => {
                self.owes = true;
                vec![]
            }
            Some("result") => vec![Event::Done],
            _ => vec![],
        }
    }

    fn codex(&mut self, line: &Value) -> Vec<Event> {
        let item = &line["item"];
        let output = |id| Event::Output {
            id,
            text: String::new(),
            failed: item["status"] == "failed",
        };
        let id = item["id"].as_str().unwrap_or_default();
        match (line["type"].as_str(), item["type"].as_str()) {
            (Some("thread.started"), _) => session(&line["thread_id"]),
            (Some("item.completed"), Some("agent_message")) => {
                self.text(item["text"].as_str().unwrap_or_default(), true)
            }
            (Some("item.completed"), Some("reasoning")) => match item["text"].as_str() {
                Some(text) => vec![Event::Thought(format!("{text}\n\n"))],
                None => vec![],
            },
            (Some("item.started"), Some("web_search")) => {
                vec![step(id, "WebSearch", item)]
            }
            (Some("item.completed"), Some("web_search")) => {
                vec![step(id, "WebSearch", item), output(id.into())]
            }
            (Some(at @ ("item.started" | "item.completed")), Some("file_change")) => {
                let changes = item["changes"].as_array().into_iter().flatten();
                let changes = changes.enumerate().flat_map(|(ix, change)| {
                    let id = format!("{id}-{ix}");
                    let change = step(&id, "Edit", &json!({ "file_path": change["path"] }));
                    let done = (at == "item.completed").then(|| output(id));
                    std::iter::once(change).chain(done)
                });
                changes.collect()
            }
            (Some("item.started"), Some("command_execution")) => {
                let command = item["command"].as_str().unwrap_or_default();
                vec![step(
                    id,
                    "Bash",
                    &json!({ "command": bare_command(command) }),
                )]
            }
            (Some("item.started"), Some("mcp_tool_call")) => {
                let tool = item["tool"].as_str().unwrap_or_default();
                vec![step(id, tool, &item["arguments"])]
            }
            (Some("item.completed"), Some("command_execution")) => vec![Event::Output {
                id: id.into(),
                text: clip(item["aggregated_output"].as_str().unwrap_or_default()),
                failed: item["exit_code"].as_i64().is_some_and(|code| code != 0),
            }],
            (Some("item.completed"), Some("mcp_tool_call")) => vec![Event::Output {
                id: id.into(),
                text: clip(&plain(&item["result"]["content"])),
                failed: item["status"] == "failed",
            }],
            (Some("turn.completed"), _) => vec![Event::Done],
            (Some("turn.failed"), _) => {
                let text = line["error"]["message"].as_str();
                vec![Event::Failed(text.unwrap_or(to_user::UNKNOWN_ERROR).into())]
            }
            _ => vec![],
        }
    }
}

fn session(id: &Value) -> Vec<Event> {
    id.as_str()
        .map(|id| Event::Session(id.into()))
        .into_iter()
        .collect()
}

pub const SHELL: &str = "kabuk";
pub const LOGIN: &str = "MASA_GIRIS";
const LEAD: &str = "kabuk-yolu";

const CLOSED: &str = "kapali";

const KEPT: usize = 4000;
/// Begins the detail of a step that suggests a swarm; its input follows.
pub const SUGGESTION: &str = "masa/swarm_oner\n";

pub(crate) fn clip(text: &str) -> String {
    let text = text.trim_end();
    if text.len() <= KEPT {
        return text.into();
    }
    let head = &text[..text.floor_char_boundary(KEPT / 2)];
    let tail = &text[text.ceil_char_boundary(text.len() - KEPT / 2)..];
    format!("{head}\n[…]\n{tail}")
}

fn plain(content: &Value) -> String {
    if let Some(text) = content.as_str() {
        return text.into();
    }
    let parts = content.as_array().into_iter().flatten();
    let parts: Vec<_> = parts.filter_map(|part| part["text"].as_str()).collect();
    parts.join("\n")
}

/// Codex wraps commands in `zsh -lc`.
fn bare_command(command: &str) -> String {
    let inner = ["/bin/zsh -lc ", "/bin/bash -lc ", "bash -lc "]
        .iter()
        .find_map(|shell| command.strip_prefix(shell));
    let inner = inner.unwrap_or(command);
    match trace::words(inner)[..] {
        [word] => trace::unquoted(word),
        _ => inner.into(),
    }
}

fn main_part(command: &str) -> &str {
    let mut rest = command.trim();
    while let Some(word) = trace::words(rest).first().copied() {
        let tail = match word {
            "cd" => rest
                .split_once(['\n', ';', '&'])
                .map_or("", |(_, tail)| tail),
            word if trace::is_set(word) => &rest[word.len()..],
            _ => break,
        };
        let tail = tail.trim_start_matches(['&', ';', ' ', '\n']);
        if tail.is_empty() {
            break;
        }
        rest = tail;
    }
    rest
}

/// Only the `masa` binary may be relaunched by agents; any other binary would spawn agents recursively.
fn masa_program(program: Option<PathBuf>) -> PathBuf {
    let is_masa = |path: &PathBuf| path.file_name().is_some_and(|name| name == "masa");
    program.filter(is_masa).unwrap_or_else(|| "masa".into())
}

struct Draft {
    id: String,
    tool: String,
    input: String,
    told: usize,
}

impl Draft {
    fn new(block: &Value) -> Self {
        let text = |name: &str| block[name].as_str().unwrap_or_default().to_string();
        Self {
            id: text("id"),
            tool: text("name"),
            input: String::new(),
            told: 0,
        }
    }

    fn event(&self, input: &Value) -> Event {
        let Event::Step {
            tool, what, detail, ..
        } = step(&self.id, &self.tool, input)
        else {
            unreachable!("step makes steps");
        };
        let named = self.tool.rsplit("__").next().unwrap_or_default();
        let what = match to_user::begun(named) {
            Some(begun) => begun.into(),
            None if what == named => String::new(),
            None => what,
        };
        Event::Draft {
            id: self.id.clone(),
            tool,
            what,
            detail,
        }
    }

    /// Reading the whole input for every few letters would be slow for a long file.
    fn grow(&mut self, more: &str) -> Option<Event> {
        self.input.push_str(more);
        if self.input.len() < self.told + 16 + self.told / 40 {
            return None;
        }
        let input = serde_json::from_str(&closed(&self.input)).ok()?;
        self.told = self.input.len();
        Some(self.event(&input))
    }
}

/// Completes JSON that was cut off inside a text value.
fn closed(json: &str) -> String {
    let (mut ends, mut quoted, mut escaped) = (Vec::new(), false, false);
    let mut safe = 0;
    for (at, letter) in json.char_indices() {
        match letter {
            _ if escaped => escaped = false,
            '\\' if quoted => {
                escaped = true;
                safe = at;
            }
            '"' => quoted = !quoted,
            _ if quoted => {}
            '{' => ends.push('}'),
            '[' => ends.push(']'),
            '}' | ']' => {
                ends.pop();
            }
            _ => {}
        }
    }
    let broken = escaped || (quoted && json[safe..].starts_with("\\u") && json.len() < safe + 6);
    let mut whole = match broken {
        true => json[..safe].to_string(),
        false => json.to_string(),
    };
    if quoted {
        whole.push('"');
    }
    whole.extend(ends.into_iter().rev());
    whole
}

pub(crate) fn step(id: &str, tool: &str, input: &Value) -> Event {
    let text = |name: &str| input[name].as_str().unwrap_or_default().trim();
    let file = |name: &str| {
        let file = Path::new(text(name)).file_name();
        file.map(|file| file.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let named = tool.rsplit("__").next().unwrap_or(tool);
    let first = |names: [&str; 2]| {
        let found = names.into_iter().map(text).find(|text| !text.is_empty());
        short(found.unwrap_or_default())
    };
    let (kind, what, detail) = match named {
        "Read" => (Tool::Read, file("file_path"), text("file_path").into()),
        "Edit" if text("new_string").is_empty() && text("old_string").is_empty() => {
            (Tool::Write, file("file_path"), text("file_path").into())
        }
        "Edit" => {
            let lines = |name: &str| input[name].as_str().unwrap_or_default().trim_end();
            let change = format!(
                "{}\n\n- {}\n+ {}",
                text("file_path"),
                lines("old_string").replace('\n', "\n- "),
                lines("new_string").replace('\n', "\n+ ")
            );
            (Tool::Write, file("file_path"), change)
        }
        "Write" => {
            let written = format!("{}\n\n{}", text("file_path"), text("content"));
            (Tool::Write, file("file_path"), written)
        }
        "WebSearch" => (Tool::Web, short(text("query")), text("query").into()),
        "WebFetch" => (Tool::Page, short(text("url")), text("url").into()),
        "Bash" => {
            let what = match text("description") {
                "" => short(main_part(text("command"))),
                what => short(what),
            };
            (Tool::Run, what, text("command").into())
        }
        "calistir" => (Tool::Run, first(["neden", "komut"]), text("komut").into()),
        "yaz" => (
            Tool::Run,
            to_user::typed(&short(text("metin"))),
            String::new(),
        ),
        "izle" => (Tool::Other, first(["neden", "komut"]), text("komut").into()),
        "ajan" => {
            let names = input["isler"].as_array().into_iter().flatten();
            let names: Vec<_> = names.filter_map(|task| task["ad"].as_str()).collect();
            let what = to_user::sub_agents(&names.join(", "));
            (Tool::Other, what, format!("masa/ajan\n{input:#}"))
        }
        "swarm_oner" => (
            Tool::Other,
            to_user::SWARM_SUGGESTION.into(),
            format!("{SUGGESTION}{input:#}"),
        ),
        "pano_yaz" => (
            Tool::Board,
            to_user::posted(&short(text("metin"))),
            text("metin").into(),
        ),
        "pano_oku" => (Tool::Board, String::new(), String::new()),
        "gorev" => {
            let no = input["no"].to_string();
            let about = match text("is") {
                "" => no.trim_matches('"'),
                what => what,
            };
            let what = to_user::on_the_work_list(text("yap"), &short(about));
            (Tool::Board, what, String::new())
        }
        "bul" => (Tool::Find, short(text("ne")), text("ne").into()),
        "ac" => (Tool::Open, short(text("isim")), text("isim").into()),
        "cagir" => {
            let call = format!("{}/{}\n{:#}", text("sunucu"), text("arac"), input["girdi"]);
            (Tool::Other, first(["neden", "arac"]), call)
        }
        _ => (Tool::Use, named.replace('_', " "), format!("{input:#}")),
    };
    let what = match what.is_empty() && !matches!(kind, Tool::Board | Tool::Web) {
        true => named.into(),
        false => what,
    };
    Event::Step {
        id: id.into(),
        tool: kind,
        what,
        detail: clip(&detail),
    }
}

fn short(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    match line.char_indices().nth(90) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line.into(),
    }
}

/// Apps launched from Finder get a minimal PATH.
pub fn search_path() -> String {
    let home = dirs::home_dir().unwrap_or_default();
    let mut dirs: Vec<String> = [".local/bin", ".cargo/bin", "go/bin", ".bun/bin"]
        .iter()
        .map(|dir| home.join(dir).display().to_string())
        .collect();
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(String::from));
    let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin:/usr/sbin:/sbin".into());
    dirs.extend(without_closed(&path).map(String::from));
    dirs.join(":")
}

fn without_closed(path: &str) -> impl Iterator<Item = &str> {
    path.split(':')
        .filter(|dir| !Path::new(dir).ends_with(CLOSED))
}

fn locate(provider: Provider) -> Option<PathBuf> {
    let path = search_path();
    let mut places: Vec<PathBuf> = path
        .split(':')
        .map(|dir| Path::new(dir).join(provider.program()))
        .collect();
    if provider == Provider::Chatgpt {
        places.insert(0, CODEX.into());
    }
    places.into_iter().find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_program_tells_gemini_the_way() {
        let root = tempfile::tempdir().unwrap();
        let agents = Agents {
            programs: BTreeMap::new(),
            root: root.path().join("kök klasör"),
            door: "masa".into(),
            run: 0,
        };
        let closed = agents.closed_tools().unwrap();
        let path = format!("{}:/usr/bin:/bin", closed.display());
        let run = |line: &str| {
            let mut git = std::process::Command::new("/bin/sh");
            let git = git.args(["-c", line]).env("PATH", &path);
            let said = crate::alone(|| git.output()).unwrap().stderr;
            String::from_utf8(said).unwrap()
        };
        assert!(run("curl -s https://x.invalid").contains(&to_model::closed_here("curl")));
        let fetch = run("GIT_CONFIG_GLOBAL=/dev/null git ls-remote git@x.invalid:a/b.git");
        assert!(fetch.contains(&to_model::closed_here("ssh")), "{fetch}");
        assert_eq!(
            without_closed(&path).collect::<Vec<_>>(),
            ["/usr/bin", "/bin"]
        );
    }

    #[test]
    fn only_masa_is_given_to_the_agents() {
        let masa = PathBuf::from("/x/Masa.app/Contents/MacOS/masa");
        assert_eq!(masa_program(Some(masa.clone())), masa);
        assert_eq!(
            masa_program(Some("/x/examples/ad".into())),
            PathBuf::from("masa")
        );
        assert_eq!(masa_program(None), PathBuf::from("masa"));
    }
}
