//! The place macOS gives apps in the menu bar. The Swift half in `ada/` draws it.
use crate::texts::to_user;
use async_channel::Sender;
use serde::Serialize;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    path::Path,
    sync::OnceLock,
};

/// macOS refuses more than 4 KB, so every text is short.
const LINE: usize = 60;
const TEXT: usize = 220;
/// A command that does not fit whole is not for answering here.
const ACTION: usize = 160;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Row {
    pub job: String,
    pub title: String,
    pub line: String,
    /// Like D97757.
    pub color: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Question {
    pub job: String,
    pub title: String,
    pub text: String,
    /// What a yes would run; empty when the agent only asks.
    pub action: String,
    pub kind: &'static str,
    /// Tells this question from a later one of the same job.
    pub token: String,
    pub choices: Vec<String>,
}

pub const ALLOW: &str = "izin";
pub const CHOICE: &str = "secenek";
pub const OPEN: &str = "ac";

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Shown {
    pub working: usize,
    pub waiting: usize,
    pub summary: String,
    pub rows: Vec<Row>,
    pub question: Option<Question>,
}

impl Shown {
    /// The Swift half shows this for a moment before it takes the place away.
    fn quiet() -> Self {
        Self {
            working: 0,
            waiting: 0,
            summary: to_user::NOTHING_RUNS.into(),
            rows: Vec::new(),
            question: None,
        }
    }
}

impl Row {
    pub fn new(job: &str, title: &str, line: &str, color: u32) -> Self {
        Self {
            job: job.into(),
            title: short(title, LINE),
            line: short(line, LINE),
            color: format!("{color:06X}"),
        }
    }
}

impl Question {
    pub fn permission(job: &str, title: &str, reason: &str, action: &str) -> Self {
        let whole = action.chars().count() <= ACTION;
        let choices = [to_user::YES, to_user::NO].map(String::from);
        Self {
            job: job.into(),
            title: short(title, LINE),
            text: short(reason, TEXT),
            action: short(action, ACTION),
            kind: ALLOW,
            token: token(&[reason, action]),
            choices: if whole { choices.into() } else { Vec::new() },
        }
    }

    /// `words` is Markdown; the question stands in its last paragraph.
    pub fn choice(job: &str, title: &str, words: &str, choices: Vec<String>) -> Self {
        let last = words.trim().rsplit("\n\n").next().unwrap_or_default();
        let plain = last.replace(['*', '`', '#'], "");
        Self {
            job: job.into(),
            title: short(title, LINE),
            text: short(&plain, TEXT),
            action: String::new(),
            kind: CHOICE,
            token: token(&[words]),
            choices,
        }
    }
}

fn token(parts: &[&str]) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    parts.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

fn short(text: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Press {
    pub kind: String,
    pub job: String,
    pub value: String,
    pub token: String,
}

static PRESSED: OnceLock<Sender<Press>> = OnceLock::new();

extern "C" fn pressed(json: *const c_char) {
    // SAFETY: the Swift side passes a string that lives until this returns.
    let json = unsafe { CStr::from_ptr(json) };
    let parts: Option<[String; 4]> = serde_json::from_slice(json.to_bytes()).ok();
    if let (Some([kind, job, value, token]), Some(sender)) = (parts, PRESSED.get()) {
        let press = Press {
            kind,
            job,
            value,
            token,
        };
        sender.try_send(press).ok();
    }
}

pub struct Island {
    show: unsafe extern "C" fn(*const c_char),
    last: Option<Shown>,
}

impl Island {
    /// `None` outside the installed app and on a macOS without that place.
    pub fn open(presses: Sender<Press>) -> Option<Self> {
        let program = std::env::current_exe().ok()?;
        let library = program.parent()?.parent()?.join("Frameworks/libada.dylib");
        let library = load(&library)?;
        PRESSED.set(presses).ok()?;
        // SAFETY: both functions are written with these signatures in `ada/kopru.swift`.
        unsafe {
            let start: unsafe extern "C" fn(extern "C" fn(*const c_char)) =
                std::mem::transmute(find(library, c"ada_basla")?);
            let show = std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const c_char)>(
                find(library, c"ada_goster")?,
            );
            start(pressed);
            Some(Self { show, last: None })
        }
    }

    pub fn show(&mut self, shown: Option<Shown>) {
        if self.last == shown {
            return;
        }
        let json =
            serde_json::to_vec(shown.as_ref().unwrap_or(&Shown::quiet())).unwrap_or_default();
        if let Ok(json) = CString::new(json) {
            // SAFETY: the string outlives the call, which copies it.
            unsafe { (self.show)(json.as_ptr()) };
        }
        self.last = shown;
    }
}

fn load(library: &Path) -> Option<*mut c_void> {
    if !library.exists() {
        return None;
    }
    let path = CString::new(library.to_str()?).ok()?;
    // SAFETY: loads our own library, which stays loaded.
    let library = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_NOW) };
    (!library.is_null()).then_some(library)
}

fn find(library: *mut c_void, name: &CStr) -> Option<*mut c_void> {
    // SAFETY: `library` came from `dlopen`.
    let function = unsafe { libc::dlsym(library, name.as_ptr()) };
    (!function.is_null()).then_some(function)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_that_does_not_fit_cannot_be_allowed_here() {
        let fits = Question::permission("a", "iş", "neden", "git push");
        assert_eq!(fits.choices, [to_user::YES, to_user::NO]);
        let long = Question::permission("a", "iş", "neden", &"x ".repeat(200));
        assert!(long.choices.is_empty());
        assert_ne!(fits.token, long.token);
    }

    #[test]
    fn everything_fits_in_what_macos_takes() {
        let long = "ğ".repeat(9000);
        let choices = vec![short(&long, 60); 4];
        let shown = Shown {
            working: 9,
            waiting: 9,
            summary: String::new(),
            rows: vec![Row::new("1a2c3af0acc-a2cc", &long, &long, 0xD97757); 4],
            question: Some(Question::choice("1a2c3af0acc-a2cc", &long, &long, choices)),
        };
        assert!(serde_json::to_vec(&shown).unwrap().len() < 4000);
    }
}
