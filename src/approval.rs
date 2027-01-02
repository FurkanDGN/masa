use crate::{
    permits::Permit,
    texts::{to_model, to_user},
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
    sync::oneshot,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub job: String,
    pub agent: String,
    pub reason: String,
    pub action: String,
    pub permit: Permit,
}

pub struct Pending {
    pub question: Question,
    /// The chat of the agent itself, when it works for another chat.
    pub from: String,
    pub reply: oneshot::Sender<bool>,
}

/// Work that an agent gives to sub-agents.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Errand {
    pub job: String,
    pub agent: String,
    pub reads: bool,
    pub tasks: Vec<Task>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task {
    #[serde(rename = "ad")]
    pub name: String,
    #[serde(rename = "gorev")]
    pub text: String,
    #[serde(rename = "kim", default)]
    pub agent: Option<String>,
}

pub struct Sent {
    pub errand: Errand,
    pub reply: oneshot::Sender<String>,
}

pub enum Arrived {
    Question(Pending),
    Errand(Sent),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Line {
    Question(Question),
    Errand(Errand),
}

pub fn socket(root: &Path) -> PathBuf {
    root.join("kapi.sock")
}

pub async fn listen(root: PathBuf, pending: async_channel::Sender<Arrived>) -> Result<()> {
    let path = socket(&root);
    std::fs::remove_file(&path).ok();
    let listener = UnixListener::bind(&path).context(to_user::SOCKET_FAILED)?;
    loop {
        let (stream, _) = listener.accept().await?;
        let pending = pending.clone();
        tokio::spawn(async move { answer(stream, pending).await.ok() });
    }
}

async fn answer(stream: UnixStream, pending: async_channel::Sender<Arrived>) -> Result<()> {
    let (read, mut write) = stream.into_split();
    let line = BufReader::new(read).lines().next_line().await?;
    let line = line.context(to_user::EMPTY_QUESTION)?;
    let question = match serde_json::from_str(&line)? {
        Line::Question(question) => question,
        Line::Errand(errand) => {
            let (reply, answer) = oneshot::channel();
            pending
                .send(Arrived::Errand(Sent { errand, reply }))
                .await?;
            let line = serde_json::to_string(&answer.await?)?;
            write.write_all(format!("{line}\n").as_bytes()).await?;
            return Ok(());
        }
    };
    let (reply, answer) = oneshot::channel();
    let from = question.job.clone();
    let question = Pending {
        question,
        from,
        reply,
    };
    pending.send(Arrived::Question(question)).await?;
    let yes = answer.await.unwrap_or(false);
    write
        .write_all(if yes { b"evet\n" } else { b"hayir\n" })
        .await?;
    Ok(())
}

pub async fn send(root: &Path, errand: &Errand) -> Result<String> {
    let stream = UnixStream::connect(socket(root)).await;
    let mut stream = stream.context(to_model::MASA_CLOSED)?;
    let mut line = serde_json::to_vec(errand)?;
    line.push(b'\n');
    stream.write_all(&line).await?;
    let answer = BufReader::new(stream).lines().next_line().await?;
    Ok(serde_json::from_str(
        &answer.context(to_model::MASA_CLOSED)?,
    )?)
}

pub async fn ask(root: &Path, question: &Question) -> bool {
    let answer = async {
        let mut stream = UnixStream::connect(socket(root)).await?;
        let mut line = serde_json::to_vec(question)?;
        line.push(b'\n');
        stream.write_all(&line).await?;
        let answer = BufReader::new(stream).lines().next_line().await?;
        anyhow::Ok(answer.as_deref() == Some("evet"))
    };
    answer.await.unwrap_or(false)
}
