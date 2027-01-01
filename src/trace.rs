//! A chain of shell commands told step by step: which ran, how long it took and what it gave.
//! The chain still runs in one shell; every step only leaves a line behind it.
use crate::texts::to_model;
use std::{
    collections::HashMap,
    ops::Range,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Join {
    First,
    And,
    Or,
    Then,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub join: Join,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    Done,
    Failed(i32),
    /// The one before it did not go the way this one waits for.
    Skipped,
    /// The shell ended in it.
    Last,
    /// Its line was cut out of a long output.
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ran {
    pub text: String,
    pub end: End,
    pub seconds: Option<f32>,
    /// A stage of its pipeline failed although the step itself did not.
    pub hidden: bool,
    pub output: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Open {
    Paren,
    Param,
    Double,
    Back,
    Brace,
    If,
    Loop,
    Case,
    Test,
}

struct Splitter {
    text: Vec<char>,
    at: usize,
    open: Vec<Open>,
    /// Start of the step being read.
    from: usize,
    join: Join,
    parts: Vec<Part>,
    word: String,
    quoted: bool,
    /// Whether the next word is the name of a command.
    names: bool,
    said: bool,
    piped: bool,
    pipes: bool,
    /// Here-documents whose text starts on the next line.
    waiting: Vec<(String, bool)>,
    breaks: Vec<Break>,
    inks: Vec<Option<Ink>>,
}

/// Where a line may end when the command is shown.
struct Break {
    end: usize,
    next: usize,
    depth: usize,
    /// Only between the stages of a pipeline that is too long for one line.
    pipe: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    /// The program that runs.
    Name,
    /// `for`, `do`, `if`…
    Word,
    /// A variable set for what follows.
    Set,
    /// Between quotes.
    Text,
    Remark,
}

/// The steps of a chain and whether a pipeline is among them. None when unsure.
fn split(command: &str) -> Option<(Vec<Part>, bool)> {
    let splitter = read(command)?;
    Some((splitter.parts, splitter.pipes))
}

fn read(command: &str) -> Option<Splitter> {
    let mut splitter = Splitter {
        text: command.chars().collect(),
        at: 0,
        open: Vec::new(),
        from: 0,
        join: Join::First,
        parts: Vec::new(),
        word: String::new(),
        quoted: false,
        names: true,
        said: false,
        piped: false,
        pipes: false,
        waiting: Vec::new(),
        breaks: Vec::new(),
        inks: vec![None; command.chars().count()],
    };
    splitter.run()?;
    Some(splitter)
}

impl Splitter {
    fn peek(&self, by: usize) -> Option<char> {
        self.text.get(self.at + by).copied()
    }

    fn run(&mut self) -> Option<()> {
        while let Some(c) = self.peek(0) {
            let top = self.open.last().copied();
            if top == Some(Open::Double) {
                let from = self.at;
                self.in_double(c);
                self.paint(from, Ink::Text);
                continue;
            }
            match c {
                '\\' => {
                    self.word.push(c);
                    self.at += 1;
                }
                '\'' => {
                    let ansi = self.word.ends_with('$');
                    let from = self.at;
                    self.skip_single(ansi)?;
                    self.paint(from, Ink::Text);
                    self.quoted = true;
                    continue;
                }
                '"' => {
                    self.quoted = true;
                    self.inks[self.at] = Some(Ink::Text);
                    self.open.push(Open::Double);
                }
                '`' if top == Some(Open::Back) => {
                    self.end_word()?;
                    self.open.pop();
                    self.quoted = true;
                }
                '`' => {
                    self.quoted = true;
                    self.open.push(Open::Back);
                    self.names = true;
                }
                '$' if self.peek(1) == Some('{') => {
                    self.quoted = true;
                    self.open.push(Open::Param);
                    self.at += 1;
                }
                '}' if top == Some(Open::Param) => drop(self.open.pop()),
                _ if top == Some(Open::Param) => {}
                '(' => {
                    self.end_word()?;
                    self.open.push(Open::Paren);
                    (self.names, self.said) = (true, true);
                }
                ')' => {
                    self.end_word()?;
                    match self.open.last() {
                        Some(Open::Paren) => drop(self.open.pop()),
                        Some(Open::Case) => {}
                        _ => return None,
                    }
                    self.names = true;
                }
                '#' if self.word.is_empty() && !self.quoted => {
                    let from = self.at;
                    while self.peek(0).is_some_and(|c| c != '\n') {
                        self.at += 1;
                    }
                    self.paint(from, Ink::Remark);
                    continue;
                }
                ' ' | '\t' => self.end_word()?,
                '\n' => {
                    self.end_word()?;
                    if !self.waiting.is_empty() {
                        self.skip_here()?;
                    }
                    if !self.piped {
                        self.cut(1, 1, Join::Then)?;
                        continue;
                    }
                }
                ';' => {
                    self.end_word()?;
                    let wide = if self.peek(1) == Some(';') { 2 } else { 1 };
                    if wide == 2 && self.open.is_empty() {
                        return None;
                    }
                    self.cut(wide, wide, Join::Then)?;
                    continue;
                }
                '&' if self.peek(1) == Some('&') => {
                    self.end_word()?;
                    self.cut(2, 2, Join::And)?;
                    continue;
                }
                '|' if self.peek(1) == Some('|') => {
                    self.end_word()?;
                    self.cut(2, 2, Join::Or)?;
                    continue;
                }
                '&' if self.peek(1) == Some('>') || self.follows_arrow() => self.word.push(c),
                '&' => {
                    self.end_word()?;
                    if self.peek(1).is_some_and(|c| "|!".contains(c)) {
                        return None;
                    }
                    self.cut(1, 0, Join::Then)?;
                    continue;
                }
                '|' if self.follows_arrow() => self.word.push(c),
                '|' => {
                    self.end_word()?;
                    if self.open.is_empty() {
                        (self.piped, self.pipes) = (true, true);
                    }
                    self.names = true;
                    if self.peek(1) == Some('&') {
                        self.at += 1;
                    }
                    self.may_break(self.at + 1, self.at + 1, true);
                }
                '<' if self.peek(1) == Some('<') => {
                    self.end_word()?;
                    if self.peek(2) == Some('<') {
                        self.at += 3;
                        continue;
                    }
                    self.at += 2;
                    self.here()?;
                    continue;
                }
                _ => self.word.push(c),
            }
            self.at += 1;
        }
        self.end_word()?;
        self.cut(0, 0, Join::Then)?;
        (self.open.is_empty() && self.waiting.is_empty() && !self.parts.is_empty()).then_some(())
    }

    fn paint(&mut self, from: usize, ink: Ink) {
        let to = self.at.min(self.inks.len());
        for place in &mut self.inks[from.min(to)..to] {
            *place = Some(ink);
        }
    }

    fn may_break(&mut self, end: usize, next: usize, pipe: bool) {
        use Open::*;
        let whole = |open: &Open| matches!(open, Brace | If | Loop | Case);
        // Between the patterns of a case a bar means something else.
        let pattern = pipe && self.open.last() == Some(&Case);
        // The text of a here-document has to follow on the very next line.
        if self.open.iter().all(whole) && !pattern && self.waiting.is_empty() {
            self.breaks.push(Break {
                end,
                next,
                depth: self.open.len(),
                pipe,
            });
        }
    }

    fn follows_arrow(&self) -> bool {
        let before = self.at.checked_sub(1).map(|ix| self.text[ix]);
        before.is_some_and(|c| c == '>' || c == '<')
    }

    fn in_double(&mut self, c: char) {
        match c {
            '\\' => self.at += 1,
            '"' => drop(self.open.pop()),
            '`' => {
                self.open.push(Open::Back);
                self.names = true;
            }
            '$' if self.peek(1) == Some('(') => {
                self.open.push(Open::Paren);
                (self.names, self.quoted) = (true, false);
                self.word.clear();
                self.at += 1;
            }
            '$' if self.peek(1) == Some('{') => {
                self.open.push(Open::Param);
                self.at += 1;
            }
            _ => {}
        }
        self.at += 1;
    }

    fn skip_single(&mut self, ansi: bool) -> Option<()> {
        self.at += 1;
        loop {
            match self.peek(0)? {
                '\\' if ansi => self.at += 1,
                '\'' => break,
                _ => {}
            }
            self.at += 1;
        }
        self.at += 1;
        Some(())
    }

    /// The mark after `<<`.
    fn here(&mut self) -> Option<()> {
        let tabs = self.peek(0) == Some('-');
        if tabs {
            self.at += 1;
        }
        while self.peek(0) == Some(' ') {
            self.at += 1;
        }
        let mut mark = String::new();
        while let Some(c) = self.peek(0) {
            match c {
                '\'' | '"' | '\\' => {}
                c if c.is_alphanumeric() || "_-.!".contains(c) => mark.push(c),
                _ => break,
            }
            self.at += 1;
        }
        self.waiting.push((mark.clone(), tabs));
        (!mark.is_empty()).then_some(())
    }

    /// Leaves `at` on the line break after the last mark, or at the end.
    fn skip_here(&mut self) -> Option<()> {
        for (mark, tabs) in std::mem::take(&mut self.waiting) {
            loop {
                let start = self.at + 1;
                if start > self.text.len() {
                    return None;
                }
                let rest = &self.text[start..];
                let end = rest.iter().position(|c| *c == '\n').unwrap_or(rest.len());
                let line: String = rest[..end].iter().collect();
                self.at = start + end;
                let line = if tabs {
                    line.trim_start_matches('\t')
                } else {
                    &line
                };
                if line == mark {
                    break;
                }
                if self.at >= self.text.len() {
                    return None;
                }
            }
        }
        Some(())
    }

    fn end_word(&mut self) -> Option<()> {
        let word = std::mem::take(&mut self.word);
        let quoted = std::mem::take(&mut self.quoted);
        if word.is_empty() && !quoted {
            return Some(());
        }
        (self.said, self.piped) = (true, false);
        let names = std::mem::take(&mut self.names);
        if quoted {
            // An assignment may come before the command's name.
            self.names = names && word.contains('=');
            return Some(());
        }
        let from = (self.at).saturating_sub(word.chars().count());
        let known = [
            "{", "}", "if", "then", "elif", "else", "fi", "for", "select", "repeat", "while",
            "until", "do", "done", "case", "esac", "!", "time",
        ];
        if names && self.open.last() != Some(&Open::Test) {
            if known.contains(&word.as_str()) {
                self.paint(from, Ink::Word);
            } else if !word.contains(['=', '$', '\\']) {
                self.paint(from, Ink::Name);
            } else if is_set(&word) {
                self.paint(from, Ink::Set);
            }
        }
        let starts = names && ["then", "else", "do"].contains(&word.as_str())
            || word == "{"
            || word == "in" && self.open.last() == Some(&Open::Case);
        let top = self.open.last().copied();
        let mut close = |open: Open| {
            (top == Some(open)).then(|| {
                self.open.pop();
            })
        };
        match word.as_str() {
            "]]" if top == Some(Open::Test) => close(Open::Test)?,
            _ if top == Some(Open::Test) => {}
            "{" => {
                self.open.push(Open::Brace);
                self.names = true;
            }
            _ if !names => {}
            "}" => close(Open::Brace)?,
            "fi" => close(Open::If)?,
            "done" => close(Open::Loop)?,
            "esac" => close(Open::Case)?,
            "[[" => self.open.push(Open::Test),
            "case" => self.open.push(Open::Case),
            "for" | "select" | "repeat" => self.open.push(Open::Loop),
            "foreach" | "coproc" => return None,
            "while" | "until" => {
                self.open.push(Open::Loop);
                self.names = true;
            }
            "if" => {
                self.open.push(Open::If);
                self.names = true;
            }
            "then" | "else" | "elif" | "do" | "!" | "time" => self.names = true,
            _ => self.names = word.contains('=') && !word.starts_with('='),
        }
        if starts {
            self.may_break(self.at, self.at, false);
        }
        Some(())
    }

    /// Ends a step here, unless it is inside something. `wide` is the length of what separates it,
    /// `drop` how much of that is left out of the step.
    fn cut(&mut self, wide: usize, drop: usize, next: Join) -> Option<()> {
        let start = self.at;
        self.at += wide;
        self.names = true;
        if wide > 0 {
            // `;;` ends a case, a single one says no more than the end of a line.
            let gone = wide == 1 && drop == 1;
            self.may_break(if gone { start } else { self.at }, self.at, false);
        }
        if !self.open.is_empty() {
            return Some(());
        }
        // A here-document's text would end up in the wrong step.
        if !self.waiting.is_empty() {
            return None;
        }
        if !self.said {
            // An empty line or a remark; what comes keeps waiting for the step before it.
            if next != Join::Then {
                return None;
            }
            self.from = self.at;
            return Some(());
        }
        let text: String = self.text[self.from..self.at - drop].iter().collect();
        self.parts.push(Part {
            join: self.join,
            text: text.trim_start().to_string(),
        });
        (self.join, self.from, self.said) = (next, self.at, false);
        Some(())
    }
}

/// Longer than this and it is told line by line.
const SHORT: usize = 72;
const WIDE: usize = 92;
/// Where a single long command is broken.
const FOLD: usize = 80;

/// Words as the shell sees them: what is quoted or inside `$( )` stays together.
pub fn words(text: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let (mut from, mut depth, mut quote) = (None, 0usize, None);
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        if quote.is_none() && depth == 0 && c.is_whitespace() {
            words.extend(from.take().map(|from| &text[from..at]));
            continue;
        }
        from.get_or_insert(at);
        match (quote, c) {
            (None | Some('"'), '\\') => drop(chars.next()),
            (None, '"' | '\'' | '`') => quote = Some(c),
            (Some(open), _) if open == c => quote = None,
            (None, '(') => depth += 1,
            (None, ')') => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    words.extend(from.map(|from| &text[from..]));
    words
}

/// A word without its quotes, as the program receives it.
pub fn unquoted(word: &str) -> String {
    let (mut told, mut quote) = (String::new(), None);
    let mut chars = word.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(open), _) if open == c => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '\\') => told.extend(chars.next()),
            (Some('"'), '\\') if chars.peek().is_some_and(|c| "$`\"\\".contains(*c)) => {
                told.extend(chars.next());
            }
            _ => told.push(c),
        }
    }
    told
}

/// Whether a word gives a variable its value.
pub fn is_set(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && !name.starts_with(|c: char| c.is_ascii_digit())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// One long command on several lines: its variables first, an option never away from its value.
fn fold(piece: &str, indent: usize) -> String {
    if piece.chars().count() <= FOLD || piece.contains(['\n', '#']) {
        return piece.into();
    }
    let words = words(piece);
    let sets = words.iter().take_while(|word| is_set(word)).count();
    if words.len() < 3 || sets == words.len() {
        return piece.into();
    }
    let mut lines: Vec<String> = Vec::new();
    let mut fill = |groups: Vec<String>, pad: &str| {
        let mut line = String::new();
        for group in groups {
            let wide = line.chars().count() + group.chars().count() + indent;
            if !line.is_empty() && wide >= FOLD {
                lines.push(std::mem::replace(&mut line, pad.into()));
            }
            if !line.trim().is_empty() {
                line.push(' ');
            }
            line.push_str(&group);
        }
        lines.push(line);
    };
    if sets > 0 {
        fill(
            words[..sets].iter().map(|word| word.to_string()).collect(),
            "",
        );
    }
    let mut groups: Vec<String> = Vec::new();
    for word in &words[sets..] {
        let option = groups.last().is_some_and(|last| {
            last.starts_with('-') && !last.contains([' ', '=']) || last.ends_with('>')
        });
        match groups.last_mut() {
            Some(last) if option && !word.starts_with(['-', '|', '>']) => {
                last.push(' ');
                last.push_str(word);
            }
            _ => groups.push(word.to_string()),
        }
    }
    fill(groups, "  ");
    lines.join(&format!(" \\\n{}", " ".repeat(indent)))
}

/// The files a command sends what it prints to, as far as the command itself tells.
pub fn writes_to(command: &str, folder: &Path) -> Vec<PathBuf> {
    let mut known: HashMap<String, String> = HashMap::new();
    let mut folder = folder.to_path_buf();
    let mut files = Vec::new();
    let value = |word: &str, known: &HashMap<String, String>| {
        let mut told = word
            .trim_end_matches([';', '&', ')'])
            .replace(['"', '\''], "");
        for (name, value) in known {
            told = told.replace(&format!("${{{name}}}"), value);
            told = told.replace(&format!("${name}"), value);
        }
        if let (Some(rest), Some(home)) = (told.strip_prefix("~/"), dirs::home_dir()) {
            told = home.join(rest).display().to_string();
        }
        (!told.is_empty() && !told.contains(['$', '*', '`', '('])).then_some(told)
    };
    let mut before = "";
    for word in words(command) {
        if is_set(word) {
            let (name, told) = word.split_once('=').unwrap_or_default();
            if let Some(told) = value(told, &known) {
                known.insert(name.into(), told);
            }
        }
        let arrow = |word: &str| {
            let rest = word.trim_start_matches(['1', '2', '&']);
            rest.starts_with('>')
                .then(|| rest.trim_start_matches(['>', '|']).len())
        };
        let file = match arrow(word) {
            Some(0) => None,
            Some(rest) => Some(&word[word.len() - rest..]),
            None if arrow(before) == Some(0) || before == "tee" && !word.starts_with('-') => {
                Some(word)
            }
            None => None,
        };
        let file = file.filter(|file| !file.starts_with('&') && !file.starts_with("/dev/"));
        files.extend(
            file.and_then(|file| value(file, &known))
                .map(|file| folder.join(file)),
        );
        if before == "cd" {
            folder.extend(value(word, &known));
        }
        if !(before == "tee" && word.starts_with('-')) {
            before = word;
        }
    }
    files
}

/// The same command as a person would write it into a file: a step a line, what is inside a loop
/// further in. Unchanged when it is short or unclear.
pub fn tidy(command: &str) -> String {
    let command = command.trim();
    if command.chars().count() <= SHORT {
        return command.into();
    }
    let Some(read) = read(command) else {
        return command.into();
    };
    let end = Break {
        end: read.text.len(),
        next: read.text.len(),
        depth: 0,
        pipe: false,
    };
    let mut told = String::new();
    let (mut from, mut depth) = (0, 0);
    let mut stages: Vec<String> = Vec::new();
    for at in read.breaks.iter().chain([&end]) {
        if at.end < from {
            continue;
        }
        let piece: String = read.text[from..at.end].iter().collect();
        let piece = fold(piece.trim(), depth * 2);
        from = at.next;
        if !piece.is_empty() {
            stages.push(piece);
        }
        if at.pipe {
            continue;
        }
        let stages = std::mem::take(&mut stages);
        let first = stages.first().map(|stage| {
            let end = stage.find(|c: char| !c.is_alphanumeric() && c != '}');
            &stage[..end.unwrap_or(stage.len())]
        });
        let Some(first) = first else {
            depth = at.depth;
            continue;
        };
        if ["do", "then"].contains(&first) {
            told.push_str("; ");
        } else {
            let out = ["done", "fi", "esac", "}", "else", "elif"].contains(&first);
            let deep = usize::saturating_sub(depth, out as usize);
            if !told.is_empty() {
                told.push('\n');
            }
            told.push_str(&"  ".repeat(deep));
        }
        let long = stages.iter().map(|s| s.chars().count() + 1).sum::<usize>() > WIDE;
        let between = match long {
            true => format!("\n{}", "  ".repeat(depth + 1)),
            false => " ".into(),
        };
        told.push_str(&stages.join(&between));
        depth = at.depth;
    }
    told
}

/// What to colour in a command, in bytes. Nothing when it is unclear.
pub fn inks(command: &str) -> Vec<(Range<usize>, Ink)> {
    let Some(read) = read(command) else {
        return Vec::new();
    };
    let mut inks: Vec<(Range<usize>, Ink)> = Vec::new();
    for ((at, c), ink) in command.char_indices().zip(read.inks) {
        let Some(ink) = ink else { continue };
        let end = at + c.len_utf8();
        match inks.last_mut() {
            Some((range, last)) if *last == ink && range.end == at => range.end = end,
            _ => inks.push((at..end, ink)),
        }
    }
    inks
}

/// `$pipestatus` is only there right after the step, so it is read first.
const TELLS: &str = r#"zmodload zsh/datetime 2>/dev/null
__masa_b() { local r=$?; __masa_t=$EPOCHREALTIME; [[ -o errexit ]] && return 0; return $r; }
__masa_e() {
  local r=$? p="${(j:|:)pipestatus}" s h=
  printf -v s '%.1f' $(( EPOCHREALTIME - __masa_t ))
  [[ $r == 0 && "|$p|" == *'|'(<1-140>|<142->)'|'* ]] && h=" ($p)"
  [[ $2 == 1 && -z $h ]] || printf '%s%s/%s: %s, %s sn%s]\n' "$__masa_m" $1 $2 $r $s "$h"
  return $r
}
"#;

/// Agents write for bash, where `$K get pods` with `K="kubectl --context x"` is four words.
pub const ZSH: [&str; 3] = ["-o", "shwordsplit", "-c"];

/// The same chain, every step followed by a line about it. None when it is better left alone.
pub fn wrap(command: &str) -> Option<String> {
    if command.starts_with("\\builtin") || command.contains("__masa_") {
        return None;
    }
    let loud = ["set -x", "set -ex", "set -eux", "xtrace", "emulate "];
    if loud.iter().any(|word| command.contains(word)) {
        return None;
    }
    let (parts, pipes) = split(command)?;
    if parts.len() < 2 && !pipes {
        return None;
    }
    let mut script = format!("{TELLS}__masa_m='{}'\n", to_model::STEP_MARK);
    for (ix, part) in parts.iter().enumerate() {
        script.push_str(match part.join {
            Join::First => "",
            Join::And => " && ",
            Join::Or => " || ",
            Join::Then => "\n",
        });
        let (now, all) = (ix + 1, parts.len());
        script.push_str(&format!(
            "{{ __masa_b\n{}\n__masa_e {now} {all}; }}",
            part.text
        ));
    }
    Some(script)
}

/// What Claude hands to its shell: its own preparations and, inside `eval`, the command.
pub fn wrap_claude(line: &str) -> Option<String> {
    let (before, command, after) = claude_command(line)?;
    let traced = wrap(&command)?.replace('\'', "'\"'\"'");
    Some(format!("{before}&& eval '{traced}'{after}"))
}

/// What stands before the command, the command itself and what follows it.
pub fn claude_command(line: &str) -> Option<(&str, String, &str)> {
    let (before, rest) = line.split_once("&& eval '")?;
    let mut command = String::new();
    let mut rest = rest;
    let after = loop {
        let (piece, more) = rest.split_once('\'')?;
        command.push_str(piece);
        match more.strip_prefix("\"'\"'") {
            Some(more) => {
                command.push('\'');
                rest = more;
            }
            None => break more,
        }
    };
    Some((before, command, after))
}

/// Reads a step's line: its number, how many there are, the exit code, the time and the rest.
fn told(line: &str) -> Option<(usize, usize, i32, f32, bool)> {
    let (count, rest) = line.split_once(": ")?;
    let (now, all) = count.split_once('/')?;
    let (code, rest) = rest.split_once(", ")?;
    let (seconds, hidden) = rest.split_once(" sn")?;
    let seconds = seconds.parse().ok()?;
    Some((
        now.parse().ok()?,
        all.parse().ok()?,
        code.parse().ok()?,
        seconds,
        !hidden.is_empty(),
    ))
}

/// The steps of a finished command; empty when it was not a chain. The second is what the shell
/// said after the last step.
pub fn steps(command: &str, output: &str) -> (Vec<Ran>, String) {
    let mut seen = Vec::new();
    // Claude puts the code of the whole in front, but every step tells its own.
    let mut rest = match output.split_once('\n') {
        Some((first, rest)) if first.starts_with("Exit code ") => rest,
        _ => output,
    };
    let mut before = String::new();
    while let Some(ix) = rest.find(to_model::STEP_MARK) {
        let line = &rest[ix + to_model::STEP_MARK.len()..];
        let end = line.find(']');
        match end.and_then(|end| Some((end, told(&line[..end])?))) {
            Some((end, told)) => {
                before.push_str(&rest[..ix]);
                seen.push((told, std::mem::take(&mut before)));
                rest = line[end + 1..].trim_start_matches('\n');
            }
            None => {
                let kept = ix + to_model::STEP_MARK.len();
                before.push_str(&rest[..kept]);
                rest = &rest[kept..];
            }
        }
    }
    before.push_str(rest);
    let Some(all) = seen.first().map(|((_, all, ..), _)| *all) else {
        return (Vec::new(), String::new());
    };
    let cut = output.contains("\n[…]\n") || output.contains(to_model::LEFT_OUT);
    let parts = split(command).map(|(parts, _)| parts);
    let parts = parts.filter(|parts| parts.len() == all);
    let mut good = true;
    let mut over = false;
    let steps = (0..all).map(|ix| {
        let part = parts.as_ref().map(|parts| &parts[ix]);
        let text = part.map(|part| part.text.trim().to_string());
        let found = seen.iter().find(|((now, ..), _)| *now == ix + 1);
        let waits = match part.map(|part| part.join) {
            Some(Join::And) => !good,
            Some(Join::Or) => good,
            _ => false,
        };
        let (end, seconds, hidden, output) = match found {
            Some(((_, _, code, seconds, hidden), output)) => {
                good = *code == 0;
                let end = if good { End::Done } else { End::Failed(*code) };
                (end, Some(*seconds), *hidden, output.trim_end().to_string())
            }
            None if cut || part.is_none() => (End::Unknown, None, false, String::new()),
            None if waits || over => (End::Skipped, None, false, String::new()),
            None => {
                over = true;
                (End::Last, None, false, String::new())
            }
        };
        Ran {
            text: text.unwrap_or_else(|| (ix + 1).to_string()),
            end,
            seconds,
            hidden,
            output,
        }
    });
    (steps.collect(), before.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(command: &str) -> Vec<String> {
        let (parts, _) = split(command).unwrap_or_default();
        let texts = parts.iter().map(|part| part.text.trim().to_string());
        texts.collect()
    }

    fn run(command: &str) -> (Vec<Ran>, String, i32) {
        let script = wrap(command).unwrap();
        let out = std::process::Command::new("/bin/zsh")
            .args(ZSH)
            .arg(&script)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
        let (steps, rest) = steps(command, &text);
        (steps, rest, out.status.code().unwrap())
    }

    #[test]
    fn a_command_kept_in_a_variable_is_split() {
        let (steps, _, code) = run(r#"K="echo a b"; $K "c  d"; F="/bin/echo x"; $F y"#);
        assert_eq!((steps[1].output.as_str(), code), ("a b c  d", 0));
        assert_eq!(steps[3].output, "x y");
    }

    #[test]
    fn a_long_command_is_told_line_by_line() {
        let command = r#"sleep 420; export K=~/x.yaml; for p in $(kubectl get pods -o name | grep front); do echo "-- $p; x"; if [ -n "$p" ]; then ls && pwd; else echo yok; fi; awk '$1>"a;b"' f | wc -l; done; for n in a b; do echo "$n $(sh -c 'a; b')"; done"#;
        let told = r#"sleep 420
export K=~/x.yaml
for p in $(kubectl get pods -o name | grep front); do
  echo "-- $p; x"
  if [ -n "$p" ]; then
    ls &&
    pwd
  else
    echo yok
  fi
  awk '$1>"a;b"' f | wc -l
done
for n in a b; do
  echo "$n $(sh -c 'a; b')"
done"#;
        assert_eq!(tidy(command), told);
        assert_eq!(tidy(told), told);
        assert_eq!(tidy("cd x && ls; pwd"), "cd x && ls; pwd");
        let word = r#""echo \$i 'a b'"' "c" \n'"#;
        assert_eq!(words(word), [word]);
        assert_eq!(unquoted(word), r#"echo $i 'a b' "c" \n"#);
        let train = "R=runs/a && DATA=/veri/kaynak/secilen HOME_DIR=/onbellek/model OFFLINE=1 .venv/bin/python -u scripts/egit.py --resume $R/s1.npz --steps 500 --save $R/s0.npz > $R/s0.log 2>&1";
        let told = r#"R=runs/a &&
DATA=/veri/kaynak/secilen HOME_DIR=/onbellek/model OFFLINE=1 \
.venv/bin/python -u scripts/egit.py --resume $R/s1.npz --steps 500 \
  --save $R/s0.npz > $R/s0.log 2>&1"#;
        assert_eq!(tidy(train), told);
        assert_eq!(tidy(told), told);
        assert_eq!(
            writes_to(train, Path::new("/is")),
            [Path::new("/is/runs/a/s0.log")]
        );
        assert_eq!(
            writes_to(
                "cd alt && ls 2>/dev/null | tee -a \"b c.txt\"; x 2> y; z >$(w)",
                Path::new("/is")
            ),
            [Path::new("/is/alt/b c.txt"), Path::new("/is/alt/y")]
        );
        let fed = format!(
            "cat <<'E' | sed 's/a/b/' && {}\na; b\nE\npwd",
            "ls ".repeat(40)
        );
        assert_eq!(tidy(&fed), fed);
        let inks = inks("for a in b; do ls 'x'; done # son");
        let inks: Vec<_> = inks.into_iter().map(|(_, ink)| ink).collect();
        use Ink::*;
        assert_eq!(inks, [Word, Word, Name, Text, Word, Remark]);
    }

    #[test]
    fn only_the_outer_chain_is_cut() {
        assert_eq!(parts("cd a && ls -l; echo b"), ["cd a", "ls -l", "echo b"]);
        for whole in [
            "for f in *; do echo $f; done",
            "if a && b; then c; else d; fi",
            "case $x in a) b;; *) c;; esac",
            "echo \"a; $(b; c \"d;e\") && f\" 'g && h'",
            "f() { a; b; }",
            "(a; b) 2>&1 | tail -3",
            "python3 - <<'E'\na; b && c\nE",
            "git commit -m \"$(cat <<'EOF'\nit's; a\nEOF\n)\"",
            "[[ a && b ]]",
            "echo a &> b",
            "echo a |\n cat",
        ] {
            assert_eq!(parts(whole), [whole]);
        }
        assert_eq!(parts("a & b # c; d\ne"), ["a &", "b # c; d", "e"]);
        assert_eq!(parts("a &&\n  b"), ["a", "b"]);
        assert!(split("cat <<E && b\na\nE").is_none());
        assert!(split("echo 'a").is_none());
    }

    #[test]
    fn every_step_tells_how_it_went() {
        let (steps, _, code) =
            run("echo bir; false && echo iki || echo $?; (exit 3) | cat; exit 7; echo");
        let ends: Vec<_> = steps.iter().map(|s| (s.end, s.output.as_str())).collect();
        let expected = [
            (End::Done, "bir"),
            (End::Failed(1), ""),
            (End::Skipped, ""),
            (End::Done, "1"),
            (End::Done, ""),
            (End::Last, ""),
            (End::Skipped, ""),
        ];
        assert_eq!((ends, code), (expected.to_vec(), 7));
        assert!(steps[4].hidden && !steps[0].hidden);
    }

    #[test]
    fn the_shell_stays_the_same() {
        let (steps, _, code) =
            run("set -e; x=5; cd /usr && pwd; false || echo $x; false; echo yok");
        assert_eq!(
            (steps[3].output.as_str(), steps[5].output.as_str()),
            ("/usr", "5")
        );
        assert_eq!(
            (steps[6].end, steps[7].end, code),
            (End::Last, End::Skipped, 1)
        );
        assert!(wrap("ls -l").is_none());
        let quiet = wrap("echo a | cat").unwrap();
        assert!(!quiet.is_empty());
        let line = "source x || true && eval 'echo '\"'\"'a b'\"'\"'; pwd' < /dev/null && pwd -P";
        let traced = wrap_claude(line).unwrap();
        assert!(traced.starts_with("source x") && traced.ends_with("' < /dev/null && pwd -P"));
    }
}
