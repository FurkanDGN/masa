//! A small MCP client: one connection per use.
use crate::texts::to_model;
use crate::{agents::search_path, catalog::Server};
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdin, ChildStdout, Command},
};

const PROTOCOL: &str = "2025-06-18";
/// Some servers turn away programs that do not say who they are.
pub const NAME: &str = concat!("masa/", env!("CARGO_PKG_VERSION"));
const START: Duration = Duration::from_secs(60);
const CALL: Duration = Duration::from_secs(600);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tool {
    pub name: String,
    pub description: String,
    #[serde(rename = "inputSchema")]
    pub input: Value,
    /// The server itself says this only reads.
    pub read_only: bool,
}

enum Link {
    Process {
        _child: Box<Child>,
        stdin: ChildStdin,
        lines: Lines<BufReader<ChildStdout>>,
    },
    Http {
        client: reqwest::Client,
        session: Option<String>,
    },
}

pub struct Connection {
    server: Server,
    link: Link,
    next_id: u64,
    /// False from the moment something is asked until its answer has come.
    sound: bool,
}

impl Connection {
    pub async fn open(server: &Server) -> Result<Self> {
        let link = match (&server.command, &server.url) {
            (Some(command), _) => {
                let mut child = crate::start(
                    Command::new(command)
                        .args(&server.args)
                        .envs(&server.env)
                        .env("PATH", search_path())
                        .stdin(Stdio::piped())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::null())
                        .kill_on_drop(true),
                )
                .with_context(|| to_model::cannot_start(command))?;
                Link::Process {
                    stdin: child.stdin.take().context(to_model::NO_INPUT)?,
                    lines: BufReader::new(child.stdout.take().context(to_model::NO_OUTPUT)?)
                        .lines(),
                    _child: Box::new(child),
                }
            }
            (None, Some(_)) => Link::Http {
                client: reqwest::Client::builder().user_agent(NAME).build()?,
                session: None,
            },
            _ => bail!(to_model::SERVER_NO_ADDRESS),
        };
        let mut connection = Self {
            server: server.clone(),
            link,
            next_id: 0,
            sound: true,
        };
        let hello = json!({
            "protocolVersion": PROTOCOL,
            "capabilities": {},
            "clientInfo": { "name": "masa", "version": env!("CARGO_PKG_VERSION") },
        });
        tokio::time::timeout(START, connection.request("initialize", hello))
            .await
            .context(to_model::SERVER_SLOW_START)??;
        connection
            .send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
            .await?;
        Ok(connection)
    }

    pub fn is_remote(&self) -> bool {
        matches!(self.link, Link::Http { .. })
    }

    /// Tokens end while the connection stays open.
    pub fn sign(&mut self, token: &str) {
        self.server.sign(token);
    }

    /// Whether it can be used again. A server that answered with an error still can.
    pub fn is_sound(&self) -> bool {
        self.sound
    }

    pub async fn tools(&mut self) -> Result<Vec<Tool>> {
        tokio::time::timeout(START, self.list())
            .await
            .context(to_model::SERVER_SLOW_LIST)?
    }

    async fn list(&mut self) -> Result<Vec<Tool>> {
        let mut tools = Vec::new();
        let mut params = json!({});
        loop {
            let page = self.request("tools/list", params).await?;
            for value in page["tools"].as_array().into_iter().flatten() {
                let mut tool: Tool = serde_json::from_value(value.clone())?;
                tool.read_only = value["annotations"]["readOnlyHint"] == true;
                tools.push(tool);
            }
            match page["nextCursor"].as_str() {
                Some(cursor) => params = json!({ "cursor": cursor }),
                None => return Ok(tools),
            }
        }
    }

    pub async fn call(&mut self, tool: &str, input: Value) -> Result<String> {
        let params = json!({ "name": tool, "arguments": input });
        let reply = tokio::time::timeout(CALL, self.request("tools/call", params))
            .await
            .context(to_model::TOOL_TOO_LONG)??;
        let parts = reply["content"].as_array().into_iter().flatten();
        let text: Vec<String> = parts
            .map(|part| match part["text"].as_str() {
                Some(text) => text.into(),
                None => to_model::cannot_show(&part["type"]),
            })
            .collect();
        let text = text.join("\n");
        if reply["isError"] == true {
            bail!("{text}");
        }
        Ok(text)
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        self.sound = false;
        let reply = self.reply(method, params).await?;
        self.sound = true;
        result(reply)
    }

    async fn reply(&mut self, method: &str, params: Value) -> Result<Value> {
        self.next_id += 1;
        let id = self.next_id;
        let message = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        if let Some(reply) = self.send(&message).await? {
            return Ok(reply);
        }
        let Link::Process { lines, .. } = &mut self.link else {
            bail!(to_model::SERVER_SILENT);
        };
        while let Some(line) = lines.next_line().await? {
            match serde_json::from_str::<Value>(&line) {
                Ok(reply) if reply["id"] == id && reply["method"].is_null() => {
                    return Ok(reply);
                }
                _ => {}
            }
        }
        bail!(to_model::SERVER_CLOSED)
    }

    /// HTTP replies come back at once; a process answers later on its own output.
    async fn send(&mut self, message: &Value) -> Result<Option<Value>> {
        match &mut self.link {
            Link::Process { stdin, .. } => {
                stdin.write_all(format!("{message}\n").as_bytes()).await?;
                stdin.flush().await?;
                Ok(None)
            }
            Link::Http { client, session } => {
                let url = self.server.url.as_deref().unwrap_or_default();
                let mut request = client
                    .post(url)
                    .header("accept", "application/json, text/event-stream")
                    .header("mcp-protocol-version", PROTOCOL)
                    .json(message);
                for (name, value) in &self.server.headers {
                    request = request.header(name, value);
                }
                if let Some(session) = session.as_deref() {
                    request = request.header("mcp-session-id", session);
                }
                let mut response = request.send().await.context(to_model::SERVER_UNREACHABLE)?;
                match response.status().as_u16() {
                    200..=299 => {}
                    401 | 403 => bail!(to_model::SIGN_IN_AGAIN),
                    code => bail!(to_model::server_error(&code)),
                }
                if let Some(id) = response.headers().get("mcp-session-id") {
                    *session = Some(id.to_str()?.into());
                }
                let id = &message["id"];
                if id.is_null() {
                    return Ok(None);
                }
                let mut body = Vec::new();
                while let Some(chunk) = response.chunk().await? {
                    body.extend_from_slice(&chunk);
                    if let Some(reply) = find_reply(&body, id) {
                        return Ok(Some(reply));
                    }
                }
                Err(anyhow!(to_model::SERVER_UNREADABLE))
            }
        }
    }
}

/// Plain JSON body, or the matching message inside an event stream.
fn find_reply(body: &[u8], id: &Value) -> Option<Value> {
    if let Ok(value) = serde_json::from_slice::<Value>(body) {
        return Some(value);
    }
    let text = String::from_utf8_lossy(body).replace("\r\n", "\n");
    let (complete, _) = text.rsplit_once("\n\n")?;
    complete.split("\n\n").find_map(|event| {
        let data: Vec<_> = event
            .lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .map(str::trim_start)
            .collect();
        let value: Value = serde_json::from_str(&data.join("\n")).ok()?;
        (value["id"] == *id && value["method"].is_null()).then_some(value)
    })
}

fn result(mut reply: Value) -> Result<Value> {
    match reply["error"]["message"].as_str() {
        Some(message) => bail!("{message}"),
        None => Ok(reply["result"].take()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_its_own_reply_out_of_an_event_stream() {
        let stream = b"event: message\r\ndata: {\"method\":\"x\",\"id\":2}\r\n\r\ndata: {\"id\":2,\"result\":7}\r\n\r\n";
        let id = json!(2);
        assert_eq!(find_reply(stream, &id).unwrap()["result"], 7);
        assert_eq!(find_reply(&stream[..60], &id), None);
        assert_eq!(
            find_reply(b"{\"id\":2,\"result\":1}", &id).unwrap()["result"],
            1
        );
    }
}
