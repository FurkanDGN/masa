//! A command in a terminal of its own, so that its questions can be answered.
use crate::agents::{Group, search_path};
use anyhow::{Context, Result};
use std::{
    fs::File,
    io::{Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::process::{CommandExt, ExitStatusExt},
    },
    path::Path,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// Silence after which the command is taken to wait for an answer.
const QUIET: Duration = Duration::from_millis(1200);
const LOOK: Duration = Duration::from_millis(100);
/// How much of what it printed is kept, in bytes.
const KEPT: usize = 256 * 1024;
const COLUMNS: u16 = 160;
const ROWS: u16 = 50;

#[derive(Default)]
struct Heard {
    bytes: Vec<u8>,
    at: Option<Instant>,
    code: Option<i32>,
}

pub struct Talk {
    pub command: String,
    keyboard: Mutex<File>,
    heard: Arc<Mutex<Heard>>,
    _group: Group,
}

fn terminal() -> Result<(File, OwnedFd)> {
    let (mut master, mut slave) = (-1, -1);
    let mut size = libc::winsize {
        ws_row: ROWS,
        ws_col: COLUMNS,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: every pointer is valid for the call, and null is allowed for the other two.
    let made = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if made != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    // SAFETY: both were just opened and belong to nobody else.
    let ends = unsafe { (File::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
    // SAFETY: only sets a flag on a descriptor that is open.
    unsafe { libc::fcntl(ends.0.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) };
    Ok(ends)
}

impl Talk {
    pub fn start(command: &str, folder: &Path) -> Result<Self> {
        let (keyboard, end) = terminal()?;
        let mut shell = Command::new("/bin/zsh");
        shell
            .args(crate::trace::ZSH)
            .arg(command)
            .current_dir(folder)
            .env("PATH", search_path())
            .env("TERM", "xterm")
            .stdin(Stdio::from(end.try_clone()?))
            .stdout(Stdio::from(end.try_clone()?))
            .stderr(Stdio::from(end));
        // SAFETY: only makes system calls that are allowed between fork and exec.
        unsafe {
            shell.pre_exec(|| {
                // Ctrl+C would do nothing if whoever started this ignores it.
                libc::signal(libc::SIGINT, libc::SIG_DFL);
                libc::signal(libc::SIGQUIT, libc::SIG_DFL);
                if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            })
        };
        let mut child = crate::alone(|| shell.spawn())?;
        // Its copies of the terminal would keep the reading below from ending.
        drop(shell);
        let group = Group(child.id() as i32);
        let heard = Arc::new(Mutex::new(Heard::default()));
        let mut screen = keyboard.try_clone()?;
        let hears = heard.clone();
        std::thread::spawn(move || {
            let mut buffer = [0; 4096];
            while let Ok(count @ 1..) = screen.read(&mut buffer) {
                let mut heard = hears.lock().unwrap();
                heard.bytes.extend_from_slice(&buffer[..count]);
                let extra = heard.bytes.len().saturating_sub(KEPT);
                heard.bytes.drain(..extra);
                heard.at = Some(Instant::now());
            }
        });
        let ends = heard.clone();
        std::thread::spawn(move || {
            let status = child.wait();
            // What it said last may still be on its way.
            std::thread::sleep(LOOK);
            let code = status.map(|s| s.code().unwrap_or(128 + s.signal().unwrap_or(0)));
            ends.lock().unwrap().code = Some(code.unwrap_or(-1));
        });
        Ok(Self {
            command: command.into(),
            keyboard: Mutex::new(keyboard),
            heard,
            _group: group,
        })
    }

    /// Types it and presses Enter; `^C` and its like are pressed as keys.
    pub fn say(&self, text: &str) -> Result<()> {
        let key = text.strip_prefix('^').filter(|key| key.len() == 1);
        let bytes = match key.and_then(|key| key.bytes().next()) {
            Some(key) if key.is_ascii_alphabetic() => vec![key.to_ascii_uppercase() - b'@'],
            _ => format!("{text}\r").into_bytes(),
        };
        let mut keyboard = self.keyboard.lock().unwrap();
        keyboard.write_all(&bytes).context("terminal")
    }

    /// Waits until it has said something and gone quiet, or has ended, and takes what it said.
    pub async fn listen(
        &self,
        patience: Duration,
        gives_way: impl Fn() -> bool,
    ) -> (String, Option<i32>) {
        let from = Instant::now();
        loop {
            tokio::time::sleep(LOOK).await;
            let mut heard = self.heard.lock().unwrap();
            let quiet = heard.at.is_some_and(|at| at.elapsed() >= QUIET);
            let spoke = !heard.bytes.is_empty() && quiet;
            if heard.code.is_some() || spoke || from.elapsed() >= patience || gives_way() {
                let bytes = std::mem::take(&mut heard.bytes);
                return (plain(&String::from_utf8_lossy(&bytes)), heard.code);
            }
        }
    }
}

/// What a terminal would show in the end, without colors and overwritten lines.
fn plain(text: &str) -> String {
    let mut lines = vec![Vec::new()];
    let mut column = 0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let line = lines.last_mut().unwrap();
        match c {
            '\x1b' => match chars.next() {
                Some('[') => {
                    let mut number = String::new();
                    let end = chars.by_ref().find(|c| {
                        number.push(*c);
                        ('@'..='~').contains(c)
                    });
                    if end == Some('K') && matches!(number.as_str(), "K" | "0K") {
                        line.truncate(column);
                    } else if end == Some('K') {
                        line.clear();
                        line.resize(column, ' ');
                    }
                }
                Some(']') => {
                    while let Some(c) = chars.next() {
                        if c == '\x07' || (c == '\x1b' && chars.next_if_eq(&'\\').is_some()) {
                            break;
                        }
                    }
                }
                Some('(' | ')') => drop(chars.next()),
                _ => {}
            },
            '\r' => column = 0,
            '\n' => {
                lines.push(Vec::new());
                column = 0;
            }
            '\x08' => column = column.saturating_sub(1),
            c if c.is_control() && c != '\t' => {}
            c => {
                match line.get_mut(column) {
                    Some(old) => *old = c,
                    None => line.push(c),
                }
                column += 1;
            }
        }
    }
    let lines = lines
        .into_iter()
        .map(|line| line.into_iter().collect::<String>());
    let lines: Vec<_> = lines.map(|line| line.trim_end().to_string()).collect();
    lines.join("\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_terminals_tricks_are_left_out() {
        let text =
            "\x1b[1mAd\x1b[0m: \x1b]0;başlık\x07\r\n%10\r%100\r\nabc\x08\x08X\r\nuzun\r\x1b[Kk";
        assert_eq!(plain(text), "Ad:\n%100\naXc\nk");
    }

    #[tokio::test]
    async fn a_question_is_heard_and_answered() {
        let command = "[[ -t 0 ]] && read 'x?Emin misin? ' && echo \"dedi: $x\"; exit 3";
        let talk = Talk::start(command, &std::env::temp_dir()).unwrap();
        let long = Duration::from_secs(8);
        let (asked, code) = talk.listen(long, || false).await;
        assert_eq!((asked.as_str(), code), ("Emin misin?", None));
        talk.say("evet").unwrap();
        let (said, code) = talk.listen(long, || false).await;
        assert!(said.ends_with("dedi: evet"), "{said:?}");
        assert_eq!(code, Some(3));

        let talk = Talk::start("sleep 30", &std::env::temp_dir()).unwrap();
        talk.say("^C").unwrap();
        assert_eq!(talk.listen(long, || false).await.1, Some(130));
    }
}
