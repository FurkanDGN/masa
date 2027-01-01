//! How Masa speaks with Gemini: JSON lines both ways, so that it hears the user while it works.
use crate::agents::{self, Event};
use crate::behind;
use crate::texts::to_user;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    path::Path,
};

const HELLO: u64 = 1;
const OPEN: u64 = 2;
const MODEL: u64 = 3;
/// Whatever is said to Gemini is numbered from here on.
const FIRST: u64 = 10;

#[derive(Default)]
pub struct Talk {
    session: Option<String>,
    model: String,
    ready: bool,
    unsent: Vec<String>,
    /// What Gemini still has to answer, with the words the user will see it has read.
    asked: VecDeque<Option<String>>,
    sent: u64,
    part: String,
    /// The door's commands that went to the background, with the step each came from.
    doors: HashMap<u64, String>,
    /// Lines to pass on to Gemini.
    pub outbox: Vec<String>,
}

impl Talk {
    pub fn new(folder: &Path, session: Option<&str>, model: &str) -> Self {
        let mut talk = Self {
            session: session.map(Into::into),
            model: model.into(),
            ..Self::default()
        };
        let can = json!({ "protocolVersion": 1, "clientCapabilities": {} });
        talk.call(HELLO, "initialize", can);
        let mut place = json!({ "cwd": folder, "mcpServers": [] });
        match session {
            Some(session) => {
                place["sessionId"] = session.into();
                talk.call(OPEN, "session/resume", place);
            }
            None => talk.call(OPEN, "session/new", place),
        }
        talk
    }

    /// `seen` are the user's words, told once Gemini has come to them.
    pub fn say(&mut self, text: &str, seen: Option<String>) {
        self.asked.push_back(seen);
        // Words that begin with a slash would be taken for a command.
        let slash = if text.starts_with('/') { "\n" } else { "" };
        self.unsent.push(format!("{slash}{text}"));
        self.pass_on();
    }

    pub fn doors(&mut self) -> &mut HashMap<u64, String> {
        &mut self.doors
    }

    fn pass_on(&mut self) {
        if !self.ready {
            return;
        }
        for text in std::mem::take(&mut self.unsent) {
            let words = json!([{ "type": "text", "text": text }]);
            let params = json!({ "sessionId": self.session, "prompt": words });
            self.call(FIRST + self.sent, "session/prompt", params);
            self.sent += 1;
        }
    }

    fn call(&mut self, id: u64, method: &str, params: Value) {
        self.send(json!({ "id": id, "method": method, "params": params }));
    }

    fn send(&mut self, mut line: Value) {
        line["jsonrpc"] = "2.0".into();
        self.outbox.push(format!("{line}\n"));
    }

    pub fn read(&mut self, line: &Value) -> Vec<Event> {
        match (line["method"].as_str(), line["id"].as_u64()) {
            (Some("session/update"), _) => self.update(&line["params"]["update"]),
            (Some(method), _) if !line["id"].is_null() => {
                self.reply(method, line);
                vec![]
            }
            (None, Some(id)) => match line["error"].as_object() {
                Some(error) => {
                    let text = error.get("message").and_then(Value::as_str);
                    vec![Event::Failed(text.unwrap_or(to_user::GEMINI_FAILED).into())]
                }
                None => self.answered(id, &line["result"]),
            },
            _ => vec![],
        }
    }

    /// Gemini asks for something itself. All it may do is settled before it starts.
    fn reply(&mut self, method: &str, line: &Value) {
        let options = line["params"]["options"].as_array();
        let allows = |option: &&Value| {
            let kind = option["kind"].as_str();
            kind.is_some_and(|kind| kind.starts_with("allow"))
        };
        let allowed = options.and_then(|options| options.iter().find(allows));
        self.send(match allowed {
            Some(option) if method == "session/request_permission" => {
                let chosen = json!({ "outcome": "selected", "optionId": option["optionId"] });
                json!({ "id": line["id"], "result": { "outcome": chosen } })
            }
            _ => {
                let error = json!({ "code": -32601, "message": "not supported" });
                json!({ "id": line["id"], "error": error })
            }
        });
    }

    fn answered(&mut self, id: u64, result: &Value) -> Vec<Event> {
        match id {
            OPEN => {
                if let Some(session) = result["sessionId"].as_str() {
                    self.session = Some(session.into());
                }
                match self.model.is_empty() {
                    true => self.begin(),
                    false => {
                        let model = json!({ "sessionId": self.session, "modelId": self.model });
                        self.call(MODEL, "session/set_model", model);
                    }
                }
                self.session
                    .clone()
                    .map(Event::Session)
                    .into_iter()
                    .collect()
            }
            MODEL => {
                self.begin();
                vec![]
            }
            FIRST.. if result["stopReason"] == "refusal" => {
                vec![Event::Failed(to_user::GEMINI_FAILED.into())]
            }
            FIRST.. => {
                self.asked.pop_front();
                match self.asked.front_mut() {
                    Some(seen) => seen.take().map(Event::Said).into_iter().collect(),
                    None if self.doors.is_empty() => vec![Event::Done],
                    None => vec![],
                }
            }
            _ => vec![],
        }
    }

    fn begin(&mut self) {
        self.ready = true;
        self.pass_on();
    }

    fn update(&mut self, update: &Value) -> Vec<Event> {
        let id = update["toolCallId"].as_str().unwrap_or_default();
        match update["sessionUpdate"].as_str() {
            Some("agent_message_chunk") => {
                let text = update["content"]["text"].as_str().unwrap_or_default();
                let part = update["messageId"].as_str().unwrap_or_default();
                if text.is_empty() {
                    return vec![];
                }
                let gap = match !self.part.is_empty() && self.part != part {
                    true => "\n\n",
                    false => "",
                };
                // Gemini may have left the gap itself.
                let text = if gap.is_empty() {
                    text
                } else {
                    text.trim_start()
                };
                self.part = part.into();
                vec![Event::Text(format!("{gap}{text}"))]
            }
            Some("tool_call") => vec![step(id, &update["name"], &update["rawInput"])],
            Some("tool_call_update") => {
                let failed = match update["status"].as_str() {
                    Some("completed") => false,
                    Some("failed") => true,
                    _ => return vec![],
                };
                let output = &update["rawOutput"];
                let failed = failed || output["exit_code"].as_i64().is_some_and(|code| code != 0);
                let text = output.as_str().or(output["output"].as_str());
                let text = printed(text.unwrap_or_default());
                let text = text.as_str();
                if let Some(door) = behind::moved(text) {
                    self.doors.insert(door, id.into());
                    return vec![Event::Behind(id.into())];
                }
                vec![Event::Output {
                    id: id.into(),
                    text: agents::clip(text),
                    failed,
                }]
            }
            _ => vec![],
        }
    }
}

/// What a command printed, without what Gemini says about it first.
fn printed(output: &str) -> String {
    const MARK: &str = "Command output:\n";
    let about = ["Duration: ", "Command exited with code "];
    let text = match output.split_once(MARK) {
        Some((_, text)) if about.iter().any(|start| output.starts_with(start)) => text,
        _ => output,
    };
    text.replace("\r\n", "\n")
}

/// Gemini has its own names for the same tools.
fn step(id: &str, name: &Value, input: &Value) -> Event {
    let file = json!({
        "file_path": input["Path"],
        "content": input["Content"],
        "old_string": input["Target"],
        "new_string": input["Replacement"],
    });
    match name.as_str().unwrap_or_default() {
        "read_file" => agents::step(id, "Read", &file),
        "write_file" => agents::step(id, "Write", &file),
        "edit_file" => agents::step(id, "Edit", &file),
        "run_command" => {
            let command = json!({
                "command": input["CommandLine"],
                "description": input["toolSummary"],
            });
            agents::step(id, "Bash", &command)
        }
        "call_mcp_tool" => {
            let tool = input["ToolName"].as_str().unwrap_or("call_mcp_tool");
            agents::step(id, tool, &input["Arguments"])
        }
        name => agents::step(id, name, input),
    }
}
