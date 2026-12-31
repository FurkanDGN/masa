//! Commands that would read a whole disk or a whole table are stopped before they start.
use crate::{store::Settings, texts::to_model};
use serde_json::Value;
use std::path::{Component, Path, PathBuf};

const SHELLS: [&str; 5] = ["sh", "bash", "zsh", "dash", "ash"];
/// They start what follows them somewhere else.
const REMOTE: [&str; 8] = [
    "kubectl", "k", "oc", "docker", "podman", "nerdctl", "crictl", "ssh",
];
/// They start what follows them right here.
const BEFORE: [&str; 13] = [
    "sudo",
    "doas",
    "time",
    "nice",
    "nohup",
    "command",
    "exec",
    "env",
    "caffeinate",
    "timeout",
    "gtimeout",
    "xargs",
    "builtin",
];
const RESERVED: [&str; 10] = [
    "do", "then", "else", "elif", "if", "while", "until", "!", "{", "}",
];
const SCANNERS: [&str; 14] = [
    "find", "gfind", "grep", "egrep", "fgrep", "ggrep", "rg", "ag", "fd", "du", "gdu", "tree",
    "ls", "gls",
];
const SQL: [&str; 11] = [
    "psql",
    "pgcli",
    "mysql",
    "mariadb",
    "mycli",
    "sqlite3",
    "duckdb",
    "clickhouse",
    "clickhouse-client",
    "sqlcmd",
    "usql",
];
const DEEPEST: usize = 6;

/// Why the command is not started; None when it may run.
pub fn stops(command: &str, folder: &Path, settings: &Settings) -> Option<String> {
    let mut look = Look {
        depth: settings.scan_depth,
        ..Look::default()
    };
    look.through(command, Some(folder.to_path_buf()), false, 0);
    if let Some(place) = look.disk.filter(|_| settings.stop_disk_scans) {
        return Some(to_model::disk_scan(&place, settings.scan_depth));
    }
    if !settings.stop_table_scans {
        return None;
    }
    let rows = settings.scan_rows;
    let wide = look.database
        || look.sql && look.texts.iter().any(|text| reads_whole_table(text, rows))
        || look.mongo && look.texts.iter().any(|text| reads_whole_collection(text));
    wide.then(|| to_model::table_scan(rows))
}

/// The same for what goes to an MCP server, where most texts are for people.
pub fn stops_input(input: &Value, settings: &Settings) -> Option<String> {
    const FOR_PEOPLE: [&str; 11] = [
        "title",
        "summary",
        "description",
        "body",
        "comment",
        "text",
        "content",
        "message",
        "markdown",
        "prompt",
        "reason",
    ];
    fn wide(value: &Value, rows: u64) -> bool {
        match value {
            Value::String(text) => !is_prose(text) && reads_whole_table(text, rows),
            Value::Array(all) => all.iter().any(|value| wide(value, rows)),
            Value::Object(all) => all.iter().any(|(key, value)| {
                let key = key.to_lowercase();
                let told = value.is_string() && FOR_PEOPLE.iter().any(|end| key.ends_with(end));
                !told && wide(value, rows)
            }),
            _ => false,
        }
    }
    let rows = settings.scan_rows;
    (settings.stop_table_scans && wide(input, rows)).then(|| to_model::table_scan(rows))
}

/// Words that sentences have and queries do not; what stands in quotes does not count.
fn is_prose(text: &str) -> bool {
    const SENTENCE: [&str; 9] = [
        "the", "an", "this", "that", "these", "your", "our", "please", "should",
    ];
    let mut words = statements(text).into_iter().flatten();
    words.any(|word| SENTENCE.contains(&word.as_str()))
}

#[derive(Default)]
struct Look {
    depth: u32,
    disk: Option<String>,
    sql: bool,
    mongo: bool,
    /// A database command that is wide by itself.
    database: bool,
    /// Whatever may hold a query.
    texts: Vec<String>,
}

impl Look {
    fn through(&mut self, text: &str, mut folder: Option<PathBuf>, away: bool, deep: usize) {
        if deep > DEEPEST {
            return;
        }
        let read = Words::read(text);
        self.texts.extend(read.bodies);
        for inner in read.inner {
            self.through(&inner, folder.clone(), away, deep + 1);
        }
        for command in read.commands {
            let words: Vec<_> = command.words.iter().map(String::as_str).collect();
            self.command(&words, command.piped, &mut folder, away, deep);
        }
    }

    fn command(
        &mut self,
        words: &[&str],
        mut piped: bool,
        folder: &mut Option<PathBuf>,
        away: bool,
        deep: usize,
    ) {
        let mut at = 0;
        while let Some(word) = words.get(at) {
            let known = name(word);
            if RESERVED.contains(word) || is_assignment(word) {
                at += 1;
            } else if BEFORE.contains(&known) {
                piped |= known == "xargs";
                at += 1;
                let option = |word: &&str| {
                    word.starts_with('-') || word.starts_with(|c: char| c.is_ascii_digit())
                };
                while words.get(at).is_some_and(option) {
                    at += 1;
                }
            } else {
                break;
            }
        }
        let words = &words[at.min(words.len())..];
        let Some(program) = words.first().map(|word| name(word)) else {
            return;
        };
        let rest = &words[1..];
        self.note_database(program, words);
        if program == "cd" {
            let to = rest.iter().find(|word| !word.starts_with('-'));
            *folder = place(to.unwrap_or(&"~"), folder.as_deref());
        } else if SHELLS.contains(&program) || program == "su" {
            let flag = |word: &&str| word.starts_with('-') && word.ends_with('c');
            if let Some(script) = rest.iter().position(flag).and_then(|ix| rest.get(ix + 1)) {
                self.through(script, folder.clone(), away, deep + 1);
            }
        } else if program == "eval" {
            self.through(&rest.join(" "), folder.clone(), away, deep + 1);
        } else if REMOTE.contains(&program) || program.starts_with('$') {
            let starts = |word: &&str| {
                let word = name(word);
                ["sudo", "env", "timeout"].contains(&word)
                    || SCANNERS.contains(&word)
                    || SHELLS.contains(&word)
            };
            if let Some(ix) = rest.iter().position(starts) {
                self.command(&rest[ix..], piped, &mut None, true, deep + 1);
            }
            if program == "ssh" {
                for script in rest.iter().filter(|word| word.contains(' ')) {
                    self.through(script, None, true, deep + 1);
                }
            }
        } else if SCANNERS.contains(&program) && self.disk.is_none() {
            self.disk = self.scan(program, rest, piped, folder.as_deref(), away);
        }
    }

    fn note_database(&mut self, program: &str, words: &[&str]) {
        let is = |word: &str, known: &[&str]| known.contains(&name(word));
        self.sql |= words.iter().any(|word| {
            is(word, &SQL) || word.starts_with('$') && word.to_lowercase().contains("sql")
        });
        self.mongo |= words.iter().any(|word| is(word, &["mongosh", "mongo"]));
        let redis = |word: &&str| is(word, &["redis-cli", "valkey-cli"]);
        if let Some(ix) = words.iter().position(redis) {
            self.database |= words[ix..]
                .iter()
                .any(|w| w.eq_ignore_ascii_case("keys") || *w == "--bigkeys" || *w == "--memkeys");
        }
        // These look for a query, they do not run it.
        if !SCANNERS.contains(&program) && program != "git" {
            self.texts.extend(words.iter().map(|word| word.to_string()));
        }
    }

    /// The wide place a program would go through.
    fn scan(
        &self,
        program: &str,
        rest: &[&str],
        piped: bool,
        folder: Option<&Path>,
        away: bool,
    ) -> Option<String> {
        let short = |letters: &[char]| {
            rest.iter()
                .any(|w| w.starts_with('-') && !w.starts_with("--") && w.contains(letters))
        };
        let long = |known: &str| rest.contains(&known);
        let plain = || rest.iter().copied().filter(|word| !word.starts_with('-'));
        let (places, limits): (Vec<&str>, &[&str]) = match program {
            "find" | "gfind" => {
                let options = ["-H", "-L", "-P", "-E", "-X", "-x", "-s", "-d"];
                let places = rest.iter().copied().skip_while(|w| options.contains(w));
                let places = places.take_while(|w| !w.starts_with(['-', '(', '!']));
                (places.collect(), &["-maxdepth"])
            }
            "grep" | "egrep" | "fgrep" | "ggrep" => {
                if !short(&['r', 'R']) && !long("--recursive") {
                    return None;
                }
                let given = rest.contains(&"-e") || rest.contains(&"-f");
                (plain().skip(usize::from(!given)).collect(), &[])
            }
            "ls" | "gls" => {
                if !short(&['R']) && !long("--recursive") {
                    return None;
                }
                (plain().collect(), &[])
            }
            "rg" | "ag" => {
                let pattern = !rest.contains(&"--files") && !rest.contains(&"-e");
                let limits: &[&str] = &["-d", "--max-depth", "--maxdepth", "--depth"];
                (plain().skip(usize::from(pattern)).collect(), limits)
            }
            "fd" => (plain().skip(1).collect(), &["-d", "--max-depth"]),
            "tree" => (plain().collect(), &["-L"]),
            // Its depth only says how much is shown.
            _ => (plain().collect(), &[]),
        };
        let shallow = rest.iter().enumerate().any(|(ix, word)| {
            limits.iter().any(|limit| {
                let value = match word.strip_prefix(limit) {
                    Some("") => rest.get(ix + 1).copied(),
                    Some(value) => Some(value.trim_start_matches('=')),
                    None => None,
                };
                let value = value.and_then(|value| value.parse::<u32>().ok());
                value.is_some_and(|value| value <= self.depth)
            })
        });
        if shallow {
            return None;
        }
        let places = match places.is_empty() {
            true if piped => return None,
            true => vec!["."],
            false => places,
        };
        places
            .into_iter()
            .find(|word| is_wide(word, folder, away))
            .map(|word| match word {
                "." => folder.map_or(word.into(), |folder| folder.display().to_string()),
                _ => word.into(),
            })
    }
}

fn name(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// None when it is not known before the command runs.
fn place(word: &str, folder: Option<&Path>) -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    let under_home = ["~", "$HOME", "${HOME}"].iter().find_map(|start| {
        let rest = word.strip_prefix(start)?;
        (rest.is_empty() || rest.starts_with('/')).then(|| rest.trim_start_matches('/'))
    });
    let path = match under_home {
        Some(rest) => home.join(rest),
        None => folder.unwrap_or(Path::new("")).join(word),
    };
    if !path.is_absolute() || path.to_string_lossy().contains('$') {
        return None;
    }
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                clean.pop();
            }
            part => clean.push(part),
        }
    }
    Some(clean)
}

fn is_wide(word: &str, folder: Option<&Path>, away: bool) -> bool {
    let bare = word.trim_end_matches('*');
    let word = match bare.len() == word.len() || bare.ends_with('/') {
        true => bare,
        false => word,
    };
    if away {
        return !word.is_empty() && word.chars().all(|c| c == '/');
    }
    let Some(path) = place(word, folder) else {
        return false;
    };
    let Some(home) = dirs::home_dir() else {
        return false;
    };
    let known = ["/System", "/System/Volumes/Data", "/Library", "/private"];
    home.starts_with(&path)
        || known.iter().any(|wide| path == Path::new(wide))
        || path == home.join("Library")
        || path == home.join("Documents")
        || path == Path::new("/Volumes")
        || path.parent() == Some(Path::new("/Volumes"))
}

#[derive(Default)]
struct Simple {
    words: Vec<String>,
    /// Its input comes from the command before it.
    piped: bool,
}

/// A command line taken apart just far enough to see what each program is given.
#[derive(Default)]
struct Words {
    commands: Vec<Simple>,
    /// What stands in `$(…)` and between backticks.
    inner: Vec<String>,
    /// Here-documents.
    bodies: Vec<String>,
}

impl Words {
    fn read(text: &str) -> Self {
        let text: Vec<char> = text.chars().collect();
        let mut read = Self::default();
        let mut now = Simple::default();
        let mut word: Option<String> = None;
        let mut waiting: Vec<String> = Vec::new();
        let mut at = 0;
        while let Some(&c) = text.get(at) {
            let next = text.get(at + 1).copied();
            match c {
                '\\' => {
                    if let Some(next) = next.filter(|c| *c != '\n') {
                        word.get_or_insert_default().push(next);
                    }
                    at += 1;
                }
                '\'' => {
                    let end = find(&text, at + 1, '\'');
                    word.get_or_insert_default().extend(&text[at + 1..end]);
                    at = end;
                }
                '"' => at = read.double(&text, at + 1, word.get_or_insert_default()),
                '`' => {
                    let end = find(&text, at + 1, '`');
                    read.inner.push(text[at + 1..end].iter().collect());
                    word.get_or_insert_default().push('$');
                    at = end;
                }
                '$' if next == Some('(') => {
                    let end = closing(&text, at + 2);
                    read.inner.push(text[at + 2..end].iter().collect());
                    word.get_or_insert_default().push('$');
                    at = end;
                }
                '#' if word.is_none() => {
                    at = find(&text, at, '\n');
                    continue;
                }
                '<' if next == Some('<') && text.get(at + 2) == Some(&'<') => {
                    now.words.extend(word.take());
                    at += 2;
                }
                '<' if next == Some('<') => {
                    now.words.extend(word.take());
                    at += 2;
                    while text.get(at).is_some_and(|c| *c == '-' || *c == ' ') {
                        at += 1;
                    }
                    let from = at;
                    while text
                        .get(at)
                        .is_some_and(|c| !c.is_whitespace() && !";|&<>)".contains(*c))
                    {
                        at += 1;
                    }
                    let end = text[from..at].iter().filter(|c| !"'\"\\".contains(**c));
                    waiting.push(end.collect());
                    continue;
                }
                '<' | '>' => {
                    if word.as_ref().is_some_and(|w| w.parse::<u32>().is_err()) {
                        now.words.extend(word.take());
                    }
                    word = None;
                    at += 1;
                    while text.get(at).is_some_and(|c| "<>&| ".contains(*c)) {
                        at += 1;
                    }
                    while text
                        .get(at)
                        .is_some_and(|c| !c.is_whitespace() && !";|&<>)".contains(*c))
                    {
                        at += 1;
                    }
                    continue;
                }
                '&' if next == Some('>') => {}
                ';' | '|' | '&' | '\n' | '(' | ')' => {
                    now.words.extend(word.take());
                    let twice = next == Some(c);
                    let piped = c == '|' && !twice;
                    // A pipe may end its line and go on in the next one.
                    let keeps = c == '\n' && now.words.is_empty() && now.piped;
                    let done = std::mem::take(&mut now);
                    now.piped = piped || keeps;
                    if !done.words.is_empty() {
                        read.commands.push(done);
                    }
                    if c == '\n' {
                        at += 1;
                        for end in waiting.drain(..) {
                            let mut body = String::new();
                            while at < text.len() {
                                let stop = find(&text, at, '\n');
                                let line: String = text[at..stop].iter().collect();
                                at = (stop + 1).min(text.len());
                                if line.trim() == end {
                                    break;
                                }
                                body.push_str(&line);
                                body.push('\n');
                            }
                            read.bodies.push(body);
                        }
                        continue;
                    }
                    at += usize::from(twice);
                }
                c if c.is_whitespace() => now.words.extend(word.take()),
                c => word.get_or_insert_default().push(c),
            }
            at += 1;
        }
        now.words.extend(word.take());
        if !now.words.is_empty() {
            read.commands.push(now);
        }
        read
    }

    /// Reads up to the closing quote and gives its place.
    fn double(&mut self, text: &[char], mut at: usize, word: &mut String) -> usize {
        while let Some(&c) = text.get(at) {
            match (c, text.get(at + 1).copied()) {
                ('"', _) => return at,
                ('\\', Some(next)) => {
                    if !"\"\\$`\n".contains(next) {
                        word.push('\\');
                    }
                    if next != '\n' {
                        word.push(next);
                    }
                    at += 1;
                }
                ('$', Some('(')) => {
                    let end = closing(text, at + 2);
                    self.inner.push(text[at + 2..end].iter().collect());
                    word.push('$');
                    at = end;
                }
                _ => word.push(c),
            }
            at += 1;
        }
        text.len()
    }
}

/// Where the sign stands next, or the end.
fn find(text: &[char], from: usize, sign: char) -> usize {
    let from = from.min(text.len());
    let found = text[from..].iter().position(|c| *c == sign);
    found.map_or(text.len(), |ix| from + ix)
}

/// The end of a `$(` that was opened just before.
fn closing(text: &[char], from: usize) -> usize {
    let (mut at, mut open) = (from.min(text.len()), 1);
    while let Some(c) = text.get(at) {
        match c {
            '\\' => at += 1,
            '\'' => at = find(text, at + 1, '\''),
            '(' => open += 1,
            ')' => open -= 1,
            _ => {}
        }
        if open == 0 {
            return at;
        }
        at += 1;
    }
    text.len()
}

fn reads_whole_collection(text: &str) -> bool {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let all = [
        ".find()",
        ".find({})",
        ".countDocuments()",
        ".countDocuments({})",
    ];
    all.iter().any(|wide| text.contains(wide)) && !text.contains(".limit(")
}

/// One `select` and what stands around it between the same brackets.
#[derive(Default)]
struct Select {
    selects: bool,
    table: bool,
    narrowed: bool,
    limited: bool,
    /// Has to see every row even when it gives only a few.
    gathers: bool,
    /// Only asks for the first or the last, which an index knows.
    edge: bool,
    /// A select inside it reads everything.
    inner: bool,
}

impl Select {
    fn is_wide(&self) -> bool {
        let short = self.limited && !self.gathers;
        let own = self.selects && self.table && !self.narrowed && !(self.edge && !self.gathers);
        (own || self.inner) && !short
    }
}

/// Whether a query goes through a whole table, as far as its words tell.
pub fn reads_whole_table(text: &str, rows: u64) -> bool {
    const STARTS: [&str; 9] = [
        "select", "with", "insert", "create", "update", "delete", "copy", "explain", "analyze",
    ];
    statements(text).iter().any(|words| {
        let first = words.iter().find(|word| *word != "(");
        first.is_some_and(|first| STARTS.contains(&first.as_str())) && is_wide_query(words, rows)
    })
}

fn is_wide_query(words: &[String], rows: u64) -> bool {
    let word = |ix: usize| words.get(ix).map(String::as_str).unwrap_or_default();
    let has = |known: &str| words.iter().any(|word| word == known);
    // `set a = 1` or `set (a, b) = …`; a sentence has no such sign.
    let sets = (0..words.len())
        .any(|ix| word(ix) == "set" && (word(ix + 1) == "(" || word(ix + 2) == "="));
    match word(0) {
        "explain" if !has("analyze") => return false,
        "analyze" => return false,
        "update" if sets && !has("where") => return true,
        "delete" if word(1) == "from" && !has("where") => return true,
        "copy" if word(1) != "(" => return has("to"),
        _ => {}
    }
    let named = |ix: usize| {
        let opens = word(ix + 2) == "(" || word(ix + 2).ends_with("materialized");
        word(ix + 1) == "as" && opens
    };
    let own: Vec<_> = (0..words.len()).filter(|ix| named(*ix)).map(word).collect();
    let mut open = vec![Select::default()];
    for ix in 0..words.len() {
        let next = word(ix + 1);
        let Some(now) = open.last_mut() else {
            return false;
        };
        match word(ix) {
            "(" => open.push(Select::default()),
            ")" => {
                let inner = open.pop().is_some_and(|select| select.is_wide());
                if let Some(around) = open.last_mut() {
                    around.inner |= inner;
                }
            }
            "union" | "intersect" | "except" => {
                let inner = now.is_wide();
                *now = Select {
                    inner,
                    ..Select::default()
                };
            }
            "select" => now.selects = true,
            "distinct" if next != "from" => now.gathers = true,
            "group" if next == "by" => now.gathers = true,
            "count" | "sum" | "avg" | "array_agg" | "string_agg" | "json_agg" | "jsonb_agg"
                if next == "(" =>
            {
                now.gathers = true;
            }
            "min" | "max" if next == "(" => now.edge = true,
            "from" if now.selects && ix > 0 && word(ix - 1) != "distinct" => {
                let system = ["pg_", "information_schema", "sqlite_", "system."];
                let system = system.iter().any(|start| next.starts_with(start));
                let made = next == "(" || word(ix + 2) == "(";
                now.table |= !system && !made && !own.contains(&next) && !next.is_empty();
            }
            "where" => {
                let always = next == "true" || (next == "1" && word(ix + 3) == "1");
                now.narrowed |= !always;
            }
            "limit" | "top" | "first" => {
                let few = |word: &str| word.parse::<u64>().map_or(word != "all", |n| n <= rows);
                now.limited |= few(next);
            }
            _ => {}
        }
    }
    open.iter().any(Select::is_wide)
}

/// The words of each statement in small letters; what stands in quotes is left out.
fn statements(text: &str) -> Vec<Vec<String>> {
    let text: Vec<char> = text.chars().collect();
    let mut all = vec![Vec::new()];
    let mut word = String::new();
    let mut at = 0;
    while at <= text.len() {
        let c = text.get(at).copied().unwrap_or(' ');
        let next = text.get(at + 1).copied();
        if c.is_alphanumeric() || "_.$\"`".contains(c) {
            if !"\"`".contains(c) {
                word.extend(c.to_lowercase());
            }
            at += 1;
            continue;
        }
        let last = all.last_mut().unwrap();
        if !word.is_empty() {
            last.push(std::mem::take(&mut word));
        }
        match c {
            '-' if next == Some('-') => at = find(&text, at, '\n'),
            '/' if next == Some('*') => {
                at += 2;
                while at < text.len() && !(text[at] == '*' && text.get(at + 1) == Some(&'/')) {
                    at += 1;
                }
                at += 1;
            }
            '\'' => {
                at = find(&text, at + 1, '\'');
                last.push("''".into());
            }
            ';' => all.push(Vec::new()),
            '(' | ')' | '=' | '*' => last.push(c.into()),
            _ => {}
        }
        at += 1;
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn stopped(command: &str) -> bool {
        let home = dirs::home_dir().unwrap();
        let folder = home.join("Documents/isler/kahveci");
        stops(command, &folder, &Settings::default()).is_some()
    }

    #[test]
    fn a_whole_disk_is_not_searched() {
        for command in [
            "find / -name '*.log' 2>/dev/null | head",
            "find ~ -maxdepth 6 -type d -name mesaj",
            "cd /tmp; ls; find $HOME -name x",
            "grep -rn token ~/",
            "grep -r token ~/Documents --include='*.rs'",
            "rg token \"$HOME\"",
            "cd ~ && rg token",
            "du -sh ~/*",
            "sudo du -d 1 /",
            "ls -laR /Users",
            "A=$(find / -name x | head -1); echo $A",
            "bash -c 'cd / && grep -r x .'",
            "timeout 20 find /System/Volumes/Data -name x",
            "kubectl exec web-0 -- sh -c 'find / -name \"index*\" | head'",
            "ssh sunucu 'cd /srv; find / -name x'",
            "rg x ../../..",
        ] {
            assert!(stopped(command), "{command}");
        }
        for command in [
            "find . -name '*.rs'",
            "find ~ -maxdepth 3 -name kahveci",
            "find ~/Documents/isler -name x",
            "grep -n token ~/.zshrc",
            "grep -rn / src",
            "rg token",
            "kubectl get pods | grep web",
            "ps aux | rg masa",
            "ls -la ~",
            "du -sh target",
            "git commit -m 'find / artık yok'",
            "cat > not.md <<'SON'\nfind / -name x\nSON",
            "echo 'grep -r x /'",
            "tree -L 2 ~",
            "kubectl exec web-0 -- find /app -name x",
        ] {
            assert!(!stopped(command), "{command}");
        }
    }

    #[test]
    fn a_whole_table_is_not_read() {
        for command in [
            "psql -c 'select * from siparis'",
            "psql -c \"SELECT count(*) FROM \\\"Siparis\\\"\"",
            "kubectl exec -i db-0 -- psql -U a -d b -c \"select ad, count(*) from siparis group by ad limit 5\"",
            "kubectl exec db-0 -- sh -c 'psql -c \"select * from siparis order by id\"'",
            "psql <<'SQL'\n\\timing\nselect * from siparis where id = 1;\nselect * from musteri;\nSQL",
            "echo 'select * from siparis' | $PSQL",
            "psql -c 'select * from siparis limit 500000'",
            "psql -c 'delete from siparis'",
            "psql -c '\\copy siparis to a.csv'",
            "psql -c 'explain analyze select * from siparis'",
            "psql -c 'with a as (select * from siparis) select * from a where x = 1'",
            "redis-cli KEYS 'oturum:*'",
            "mongosh dukkan --eval 'db.siparis.find()'",
        ] {
            assert!(stopped(command), "{command}");
        }
        for command in [
            "psql -c 'select * from siparis limit 20'",
            "psql -c \"select * from siparis where ad = 'from x'\"",
            "psql -c 'select 1'",
            "psql -c '\\d siparis'",
            "psql -c 'select count(*) from siparis where gun > now()'",
            "psql -c 'select count(*) from (select 1 from siparis limit 1000) x'",
            "psql -c 'select max(id) from siparis'",
            "psql -c 'select relname, reltuples from pg_class'",
            "psql -c 'explain select * from siparis'",
            "psql -c 'select extract(epoch from now())'",
            "psql -c 'select * from generate_series(1, 5)'",
            "psql -c 'with a as (select * from siparis where x = 1) select * from a'",
            "psql -c 'insert into siparis values (1)'",
            "grep -rn 'select * from siparis' src",
            "redis-cli --scan --pattern 'oturum:*'",
            "redis-cli get keyset",
            "kubectl delete pod eski; psql -c 'select 1'",
        ] {
            assert!(!stopped(command), "{command}");
        }
    }

    #[test]
    fn the_settings_decide() {
        let home = dirs::home_dir().unwrap();
        let mut settings = Settings::default();
        let (disk, table) = ("find ~ -maxdepth 6", "psql -c 'select * from a limit 5000'");
        assert!(stops(disk, &home, &settings).is_some());
        assert!(stops(table, &home, &settings).is_some());
        (settings.scan_depth, settings.scan_rows) = (6, 10_000);
        assert!(stops(disk, &home, &settings).is_none());
        assert!(stops(table, &home, &settings).is_none());
        (settings.stop_disk_scans, settings.stop_table_scans) = (false, false);
        assert!(stops("find /", &home, &settings).is_none());
        assert!(stops("psql -c 'select * from a'", &home, &settings).is_none());
        let query = serde_json::json!({ "sql": "select * from a" });
        assert!(stops_input(&query, &settings).is_none());
        assert!(stops_input(&query, &Settings::default()).is_some());
    }

    #[test]
    fn a_sentence_is_not_a_query() {
        let stopped = |input| stops_input(&input, &Settings::default()).is_some();
        for input in [
            json!({ "note": "Update the settings page and set the new title" }),
            json!({ "note": "Update settings page and set new title" }),
            json!({ "query": "Select the address from the list" }),
            json!({ "fields": { "summary": "Delete from backlog" } }),
            json!({ "body": [{ "text": "Select language from menu" }] }),
            json!({ "sql": "select * from a where ad = 'x'" }),
        ] {
            assert!(!stopped(input.clone()), "{input}");
        }
        for input in [
            json!({ "sql": "update a set b = 1" }),
            json!({ "sql": "update only a set (b, c) = (1, 2)" }),
            json!({ "query": "delete from a" }),
            json!({ "params": ["select ad from a"] }),
            json!({ "sql": "select * from a where ad = 'the' ; select * from b" }),
            json!({ "sql": "select 'the' from a" }),
        ] {
            assert!(stopped(input.clone()), "{input}");
        }
    }
}
