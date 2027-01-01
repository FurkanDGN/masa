//! Gemini is locked in and so is all it starts. Its door stands outside, and what it starts
//! is only this way to it.
use crate::agents::{Group, search_path};
use anyhow::{Context as _, Result};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::{
    io::{AsyncWriteExt as _, copy, stdin, stdout},
    net::{UnixListener, UnixStream},
    process::Command,
    task::JoinSet,
};

/// Names the socket; where it is set, `kapi` is the way and not the door.
pub const WAY: &str = "MASA_KOPRU";

/// Takes the socket away with the agent.
pub struct Bridge {
    socket: PathBuf,
    _doors: JoinSet<()>,
}

impl Drop for Bridge {
    fn drop(&mut self) {
        std::fs::remove_file(&self.socket).ok();
    }
}

impl Bridge {
    pub fn open(socket: PathBuf, door: PathBuf, env: Value, folder: PathBuf) -> Result<Self> {
        if let Some(folder) = socket.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let listener = UnixListener::bind(&socket)?;
        let mut doors = JoinSet::new();
        doors.spawn(async move {
            let mut open = JoinSet::new();
            while let Ok((stream, _)) = listener.accept().await {
                let (door, env, folder) = (door.clone(), env.clone(), folder.clone());
                open.spawn(async move { serve(stream, &door, &env, &folder).await.ok() });
            }
        });
        Ok(Self {
            socket,
            _doors: doors,
        })
    }
}

async fn serve(stream: UnixStream, door: &Path, env: &Value, folder: &Path) -> Result<()> {
    let mut command = Command::new(door);
    for (name, value) in env.as_object().into_iter().flatten() {
        command.env(name, value.as_str().unwrap_or_default());
    }
    command
        .arg("kapi")
        .env("PATH", search_path())
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .kill_on_drop(true);
    let mut child = crate::start(&mut command)?;
    let _group = child.id().map(|id| Group(id as i32));
    let mut input = child.stdin.take().context("stdin")?;
    let mut output = child.stdout.take().context("stdout")?;
    let (mut read, mut write) = stream.into_split();
    let asks = async {
        copy(&mut read, &mut input).await.ok();
        drop(input);
    };
    let answers = async {
        copy(&mut output, &mut write).await.ok();
    };
    tokio::select! {
        _ = answers => {}
        _ = async { asks.await; child.wait().await } => {}
    }
    Ok(())
}

/// What the agent starts: it only passes on what is said.
pub async fn cross(socket: &Path) -> Result<()> {
    let (read, mut write) = UnixStream::connect(socket).await?.into_split();
    let asks = async {
        copy(&mut stdin(), &mut write).await.ok();
        write.shutdown().await.ok();
        std::future::pending::<()>().await
    };
    let answers = async {
        let mut stdout = stdout();
        let mut buffer = [0; 8192];
        loop {
            read.readable().await?;
            match read.try_read(&mut buffer) {
                Ok(0) => return Ok(()),
                Ok(count) => {
                    stdout.write_all(&buffer[..count]).await?;
                    stdout.flush().await?;
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(error.into()),
            }
        }
    };
    tokio::select! {
        _ = asks => Ok(()),
        done = answers => done,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;
    use tokio::io::AsyncReadExt as _;

    #[tokio::test]
    async fn the_door_outside_hears_and_answers() {
        let dir = tempfile::tempdir().unwrap();
        let door = dir.path().join("door");
        let script = "#!/bin/sh\nread said\necho \"$1 $WHO $said\"\n";
        std::fs::write(&door, script).unwrap();
        std::fs::set_permissions(&door, std::fs::Permissions::from_mode(0o755)).unwrap();
        let socket = dir.path().join("yol.sock");
        let env = serde_json::json!({ "WHO": "masa" });
        let bridge = Bridge::open(socket.clone(), door, env, dir.path().into()).unwrap();
        let mut stream = UnixStream::connect(&socket).await.unwrap();
        stream.write_all(b"merhaba\n").await.unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.unwrap();
        assert_eq!(answer, "kapi masa merhaba\n");
        drop(bridge);
        assert!(!socket.exists());
    }
}
