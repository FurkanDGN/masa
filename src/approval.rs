//! The door asks here before anything leaves the project folder.
use crate::{permits::Permit, texts::to_user};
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
    /// Why the agent wants this, in its own words.
    pub reason: String,
    /// Exactly what will run.
    pub action: String,
    /// What a lasting yes would cover.
    pub permit: Permit,
}

pub struct Pending {
    pub question: Question,
    pub reply: oneshot::Sender<bool>,
}

pub fn socket(root: &Path) -> PathBuf {
    root.join("kapi.sock")
}

pub async fn listen(root: PathBuf, pending: async_channel::Sender<Pending>) -> Result<()> {
    let path = socket(&root);
    std::fs::remove_file(&path).ok();
    let listener = UnixListener::bind(&path).context(to_user::SOCKET_FAILED)?;
    loop {
        let (stream, _) = listener.accept().await?;
        let pending = pending.clone();
        tokio::spawn(async move { answer(stream, pending).await.ok() });
    }
}

async fn answer(stream: UnixStream, pending: async_channel::Sender<Pending>) -> Result<()> {
    let (read, mut write) = stream.into_split();
    let line = BufReader::new(read).lines().next_line().await?;
    let line = line.context(to_user::EMPTY_QUESTION)?;
    let question = serde_json::from_str(&line)?;
    let (reply, answer) = oneshot::channel();
    let question = Pending { question, reply };
    pending.send(question).await?;
    let yes = answer.await.unwrap_or(false);
    write
        .write_all(if yes { b"evet\n" } else { b"hayir\n" })
        .await?;
    Ok(())
}

/// False when the user says no or Masa is closed.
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
