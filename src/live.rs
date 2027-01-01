//! What a command has printed so far, the same for every agent.
use crate::agents::{Event, clip};
use crate::model::Tool;
use crate::texts::to_model;
use crate::trace;
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    hash::{DefaultHasher, Hash as _, Hasher as _},
    io::{Read, Seek, SeekFrom},
    os::unix::ffi::OsStrExt as _,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// Only the end of it is of use while it still grows.
const LINES: usize = 12;
const BYTES: u64 = 6000;

/// Names the folder where the shell leaves what it prints, for the window to read.
pub const FOLDER: &str = "MASA_CANLI";

/// Ties a file to the command whose words these are.
fn mark(command: &str) -> String {
    let mut hasher = DefaultHasher::new();
    clip(command.trim()).hash(&mut hasher);
    format!("{:x}-", hasher.finish())
}

/// Called in the shell itself: what `line` prints for `command` is also found in Masa's folder.
pub fn tell(line: &str, command: &str) -> String {
    let Some(folder) = std::env::var_os(FOLDER).map(PathBuf::from) else {
        return line.into();
    };
    let file = folder.join(format!("{}{}", mark(command), std::process::id()));
    // SAFETY: only asks what kind of output this process has.
    let kind = unsafe {
        let mut about: libc::stat = std::mem::zeroed();
        match libc::fstat(1, &mut about) {
            0 => about.st_mode & libc::S_IFMT,
            _ => 0,
        }
    };
    match kind {
        libc::S_IFREG => {
            let mut path = [0u8; libc::PATH_MAX as usize];
            // SAFETY: the system writes at most PATH_MAX bytes here.
            let found = unsafe { libc::fcntl(1, libc::F_GETPATH, path.as_mut_ptr()) };
            let path = path.split(|byte| *byte == 0).next().unwrap_or_default();
            if found == 0 {
                let path = std::ffi::OsStr::from_bytes(path);
                std::os::unix::fs::symlink(path, &file).ok();
            }
            line.into()
        }
        libc::S_IFIFO if File::create(&file).is_ok() => copied(line, &file),
        _ => line.into(),
    }
}

fn copied(line: &str, file: &Path) -> String {
    let file = file.display().to_string().replace('\'', "'\"'\"'");
    format!("exec > >(exec /usr/bin/tee '{file}') 2>&1\n{line}")
}

/// The same for a command Masa itself runs.
pub fn tell_own(line: &str, command: &str) -> String {
    let folder = std::env::var_os(FOLDER).map(PathBuf::from);
    let mark = mark(command);
    let file = folder.and_then(|folder| {
        tempfile::Builder::new()
            .prefix(&mark)
            .tempfile_in(folder)
            .ok()?
            .keep()
            .ok()
    });
    file.map_or_else(|| line.into(), |(_, file)| copied(line, &file))
}

struct Run {
    id: String,
    mark: String,
    /// Its own file is already among `files`.
    found: bool,
    files: Vec<PathBuf>,
    since: SystemTime,
    told: String,
}

#[derive(Default)]
pub struct Live {
    folder: PathBuf,
    /// The folder of `FOLDER`.
    told: PathBuf,
    /// Where the agent itself keeps what its commands print, a file for each.
    logs: Option<PathBuf>,
    taken: HashSet<PathBuf>,
    runs: Vec<Run>,
}

impl Live {
    pub fn new(folder: &Path, told: PathBuf) -> Self {
        Self {
            folder: folder.into(),
            told,
            ..Self::default()
        }
    }

    pub fn keeps_logs_in(&mut self, folder: PathBuf) {
        self.logs = Some(folder);
    }

    pub fn is_idle(&self) -> bool {
        self.runs.is_empty()
    }

    pub fn hear(&mut self, event: &Event) {
        match event {
            Event::Step {
                id,
                tool: Tool::Run,
                detail,
                ..
            } => self.runs.push(Run {
                id: id.clone(),
                mark: mark(detail),
                found: false,
                files: trace::writes_to(detail, &self.folder),
                since: SystemTime::now(),
                told: String::new(),
            }),
            Event::Output { id, .. } => self.runs.retain(|run| run.id != *id),
            _ => {}
        }
    }

    pub fn look(&mut self) -> Vec<Event> {
        self.find_logs();
        let mut events = Vec::new();
        for run in &mut self.runs {
            let fresh = run.files.iter().filter_map(|file| {
                let about = fs::metadata(file).ok()?;
                let at = about.modified().ok()?;
                (at >= run.since && about.len() > 0).then_some((at, file))
            });
            let Some((_, file)) = fresh.max() else {
                continue;
            };
            let text = end_of(file).unwrap_or_default();
            if !text.is_empty() && text != run.told {
                run.told = text.clone();
                let id = run.id.clone();
                events.push(Event::Progress { id, text });
            }
        }
        events
    }

    /// The agent's own logs do not name their command, but they appear in the order the commands began.
    fn find_logs(&mut self) {
        let told = fs::read_dir(&self.told).into_iter().flatten().flatten();
        for file in told.map(|file| file.path()) {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            let same = |run: &&mut Run| !run.found && name.starts_with(&run.mark);
            if self.taken.contains(&file) {
                continue;
            }
            if let Some(run) = self.runs.iter_mut().find(same) {
                run.found = true;
                run.files.push(file.clone());
                self.taken.insert(file);
            }
        }
        let folders = self
            .logs
            .iter()
            .filter_map(|folder| fs::read_dir(folder).ok());
        let files = folders.flatten().flatten();
        let made: BTreeMap<SystemTime, PathBuf> = files
            .filter(|file| !self.taken.contains(&file.path()))
            .filter_map(|file| Some((file.metadata().ok()?.created().ok()?, file.path())))
            .collect();
        for (at, file) in made {
            let waits = |run: &&mut Run| run.since <= at && !run.files.contains(&file);
            let logged = |run: &Run| run.files.iter().any(|file| self.taken.contains(file));
            if let Some(run) = self.runs.iter_mut().filter(waits).find(|run| !logged(run)) {
                run.files.push(file.clone());
                self.taken.insert(file);
            }
        }
    }
}

fn end_of(file: &Path) -> std::io::Result<String> {
    let mut file = File::open(file)?;
    let from = file.metadata()?.len().saturating_sub(BYTES);
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    file.take(BYTES).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
    let skipped = usize::from(from > 0);
    // A progress bar writes over its own line.
    let lines = text.lines().skip(skipped).map(|line| {
        let line = line.trim_end_matches('\r');
        line.rsplit('\r').next().unwrap_or(line)
    });
    let lines = lines.filter(|line| !line.starts_with(to_model::STEP_MARK));
    let lines: Vec<&str> = lines.collect();
    let text = lines[lines.len().saturating_sub(LINES)..].join("\n");
    Ok(text.trim_end().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(id: &str, command: &str) -> Event {
        Event::Step {
            id: id.into(),
            tool: Tool::Run,
            what: String::new(),
            detail: command.into(),
        }
    }

    fn progress(id: &str, text: &str) -> Event {
        let (id, text) = (id.into(), text.into());
        Event::Progress { id, text }
    }

    #[test]
    fn a_command_is_followed_while_it_runs() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("tasks");
        fs::create_dir(&logs).unwrap();
        fs::write(logs.join("eski.log"), "eski").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let mut live = Live::new(dir.path(), dir.path().join("canli"));
        live.keeps_logs_in(logs.clone());
        live.hear(&run("a", "R=kayit && ./egit > $R.log 2>&1"));
        live.hear(&run("b", "./say"));
        assert_eq!(live.look(), []);
        fs::write(
            dir.path().join("kayit.log"),
            "adım 1\nadım 2  %10\radım 2  %90",
        )
        .unwrap();
        fs::write(logs.join("1.log"), "").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(logs.join("2.log"), "bir\r\niki\r\n").unwrap();
        let told = [
            progress("a", "adım 1\nadım 2  %90"),
            progress("b", "bir\niki"),
        ];
        assert_eq!(live.look(), told);
        assert_eq!(live.look(), [], "değişmeyen yeniden söylenmez");
        for id in ["a", "b"] {
            live.hear(&Event::Output {
                id: id.into(),
                text: String::new(),
                failed: false,
            });
        }
        assert!(live.is_idle());

        fs::create_dir(dir.path().join("canli")).unwrap();
        let file = dir.path().join("canli").join(mark("./uzun"));
        fs::write(&file, "başladı\n").unwrap();
        live.hear(&run("c", "./başka"));
        live.hear(&run("d", "./uzun"));
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(&file, "[adım 1/2: 0, 0.0 sn]\nsürüyor\n").unwrap();
        assert_eq!(live.look(), [progress("d", "sürüyor")]);
    }
}
