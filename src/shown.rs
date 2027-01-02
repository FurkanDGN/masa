//! What a step did, made readable.
use crate::texts::to_user;
use serde_json::Value;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Same,
    Gone,
    New,
}

/// Line diff is quadratic; larger inputs are not compared.
const PAIRS: usize = 250_000;

pub fn change(detail: &str) -> Option<(&str, Vec<(Side, String)>)> {
    let (file, lines) = detail.split_once("\n\n")?;
    let (mut old, mut new) = (Vec::new(), Vec::new());
    for line in lines.split('\n') {
        let side = match line.as_bytes().first()? {
            b'-' if new.is_empty() => &mut old,
            b'+' => &mut new,
            _ => return None,
        };
        side.push(line[1..].strip_prefix(' ').unwrap_or(&line[1..]));
    }
    if old.is_empty() || new.is_empty() {
        return None;
    }
    let nothing = |side: &Vec<&str>| side.iter().all(|line| line.trim().is_empty());
    if nothing(&old) {
        old.clear();
    }
    if nothing(&new) {
        new.clear();
    }
    let filled = old
        .iter()
        .chain(&new)
        .filter(|line| !line.trim().is_empty());
    let indent = |line: &&str| line.len() - line.trim_start_matches([' ', '\t']).len();
    let indent = filled.map(indent).min().unwrap_or(0);
    let mut blocks: Vec<(Side, String)> = Vec::new();
    for (side, line) in compare(&old, &new) {
        let line = line.get(indent..).unwrap_or_default();
        match blocks.last_mut() {
            Some((last, text)) if *last == side => {
                text.push('\n');
                text.push_str(line);
            }
            _ => blocks.push((side, line.into())),
        }
    }
    Some((file, blocks))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lines {
    Changed { new: usize, gone: usize },
    Whole(usize),
}

pub fn lines(detail: &str) -> Option<Lines> {
    let Some((_, blocks)) = change(detail) else {
        let (_, text) = detail.split_once("\n\n")?;
        return Some(Lines::Whole(text.lines().count()));
    };
    let count = |side: Side| {
        let blocks = blocks.iter().filter(|(of, _)| *of == side);
        blocks.map(|(_, text)| text.split('\n').count()).sum()
    };
    let (new, gone) = (count(Side::New), count(Side::Gone));
    Some(Lines::Changed { new, gone })
}

fn compare<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<(Side, &'a str)> {
    let mut told = Vec::new();
    if old.len() * new.len() > PAIRS {
        told.extend(old.iter().map(|line| (Side::Gone, *line)));
        told.extend(new.iter().map(|line| (Side::New, *line)));
        return told;
    }
    let mut common = vec![vec![0u32; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            common[i][j] = match old[i] == new[j] {
                true => common[i + 1][j + 1] + 1,
                false => common[i + 1][j].max(common[i][j + 1]),
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            told.push((Side::Same, old[i]));
            (i, j) = (i + 1, j + 1);
        } else if j == new.len() || (i < old.len() && common[i + 1][j] >= common[i][j + 1]) {
            told.push((Side::Gone, old[i]));
            i += 1;
        } else {
            told.push((Side::New, new[j]));
            j += 1;
        }
    }
    told
}

pub fn says_itself(command: &str, output: &str) -> bool {
    let Some(said) = command.trim().strip_prefix("echo ") else {
        return false;
    };
    let said = said.trim();
    let bare = ['"', '\'']
        .iter()
        .find_map(|quote| said.strip_prefix(*quote)?.strip_suffix(*quote));
    bare.unwrap_or(said) == output.trim()
}

pub fn parts(output: &str) -> Vec<(bool, String)> {
    let mut parts: Vec<(bool, Vec<&str>)> = Vec::new();
    for line in output.lines() {
        let line = line.trim_end();
        let table = line.trim_start().contains("   ") && !line.contains('\t');
        let row = table || line.trim_start().contains("  ");
        match parts.last_mut() {
            Some((true, lines)) if row => lines.push(line),
            Some((false, lines)) if !table => lines.push(line),
            _ => parts.push((table, vec![line])),
        }
    }
    let told = parts.into_iter().map(|(table, lines)| match table {
        true => (true, closer(&lines)),
        false => (false, lines.join("\n")),
    });
    told.collect()
}

fn closer(lines: &[&str]) -> String {
    let lines: Vec<Vec<char>> = lines.iter().map(|line| line.chars().collect()).collect();
    let width = lines.iter().map(Vec::len).max().unwrap_or(0);
    let mut kept = Vec::new();
    let (mut begun, mut gap) = (false, 0);
    for column in 0..width {
        let blank = |line: &Vec<char>| line.get(column).is_none_or(|c| *c == ' ');
        gap = if lines.iter().all(blank) { gap + 1 } else { 0 };
        begun |= gap == 0;
        if !begun || gap <= 2 {
            kept.push(column);
        }
    }
    let lines = lines.iter().map(|line| {
        let line: String = kept.iter().filter_map(|column| line.get(*column)).collect();
        line.trim_end().to_string()
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// Completes JSON that was cut off inside a text value.
pub fn closed(json: &str) -> String {
    let (mut ends, mut quoted, mut escaped) = (Vec::new(), false, false);
    let mut safe = 0;
    for (at, letter) in json.char_indices() {
        match letter {
            _ if escaped => escaped = false,
            '\\' if quoted => {
                escaped = true;
                safe = at;
            }
            '"' => quoted = !quoted,
            _ if quoted => {}
            '{' => ends.push('}'),
            '[' => ends.push(']'),
            '}' | ']' => {
                ends.pop();
            }
            _ => {}
        }
    }
    let broken = escaped || (quoted && json[safe..].starts_with("\\u") && json.len() < safe + 6);
    let mut whole = match broken {
        true => json[..safe].to_string(),
        false => json.to_string(),
    };
    if quoted {
        whole.push('"');
    }
    whole.extend(ends.into_iter().rev());
    whole
}

const KEYS: [&str; 2] = ["key", "number"];
const TITLES: [&str; 14] = [
    "subject",
    "title",
    "summary",
    "displayName",
    "display_name",
    "name",
    "message",
    "error",
    "msg",
    "text",
    "description",
    "body_md",
    "body",
    "raw",
];
const PEOPLE: [&str; 5] = ["from", "sender", "author", "user", "assignee"];
const STATES: [&str; 3] = ["status", "state", "result"];
/// Objects that only hold the real fields.
const HOLDERS: [&str; 3] = ["fields", "payload", "data"];
/// What only programs need.
const PLUMBING: [&str; 10] = [
    "id",
    "uuid",
    "self",
    "expand",
    "links",
    "avatarUrls",
    "iconUrl",
    "isLast",
    "nextPageToken",
    "pagelen",
];
/// An object with no more fields than this is shown nearly whole.
const FEW_FIELDS: usize = 6;

pub fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(fields) => fields.is_empty(),
        _ => false,
    }
}

fn is_list(value: &Value) -> bool {
    let many = value.as_array().into_iter().flatten();
    many.clone().any(Value::is_object)
}

/// A short text for a value: itself, or the name of what it holds.
fn called(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !is_empty(value) => {
            Some(text.split_whitespace().collect::<Vec<_>>().join(" "))
        }
        Value::Number(number) => Some(number.to_string()),
        Value::Object(fields) => TITLES
            .iter()
            .find_map(|name| fields.get(*name).filter(|v| v.is_string()).and_then(called)),
        _ => None,
    }
}

/// One line that says what an object is about.
pub fn headline(value: &Value) -> String {
    let Some(fields) = value.as_object() else {
        return called(value).unwrap_or_default();
    };
    let held = HOLDERS
        .iter()
        .filter_map(|name| fields.get(*name)?.as_object());
    let all: Vec<_> = std::iter::once(fields).chain(held).collect();
    let find = |names: &[&str]| {
        let mut found = names
            .iter()
            .flat_map(|name| all.iter().filter_map(move |fields| fields.get(*name)));
        found.find_map(called)
    };
    let mut parts: Vec<String> = Vec::new();
    for part in [&KEYS[..], &TITLES, &PEOPLE, &STATES].map(find) {
        parts.extend(part.filter(|part| !parts.contains(part)));
    }
    if parts.is_empty() {
        let plain = fields.iter().filter(|(_, v)| !v.is_object());
        let plain = plain.filter_map(|(name, v)| Some(format!("{name} {}", called(v)?)));
        parts.extend(plain.take(3));
    }
    parts.join(" · ")
}

type Named<'a> = Vec<(&'a String, &'a Value)>;

/// The fields that tell the most, and the others.
pub fn telling(fields: &serde_json::Map<String, Value>) -> (Named<'_>, Named<'_>) {
    if fields.len() <= FEW_FIELDS {
        let (rest, told): (Named, Named) = fields
            .iter()
            .partition(|(name, value)| is_empty(value) || PLUMBING.contains(&name.as_str()));
        return match told.is_empty() || rest.len() < 2 {
            true => (fields.iter().collect(), Vec::new()),
            false => (told, rest),
        };
    }
    let ranks = [&KEYS[..], &TITLES, &PEOPLE, &STATES, &HOLDERS];
    let known = |name: &str| ranks.iter().any(|names| names.contains(&name));
    let (mut told, mut rest): (Named, Named) = fields
        .iter()
        .partition(|(name, value)| !is_empty(value) && (known(name) || is_list(value)));
    if told.is_empty() {
        let mut left = FEW_FIELDS;
        (told, rest) = rest.into_iter().partition(|(_, value)| {
            let taken = left > 0 && !is_empty(value) && !value.is_object();
            left -= usize::from(taken);
            taken
        });
    }
    (told, rest)
}

/// What a tool was sent or gave back, in pieces people can read.
#[derive(Debug, PartialEq)]
pub enum Told {
    Text(String),
    Fields(Value),
    /// One of many records, such as a line of a log.
    Record(Value),
    /// What is left of JSON that was cut in the middle.
    Cut(String),
}

const CUT: &str = "\n[…]\n";

fn has_names(value: &Value) -> bool {
    match value {
        Value::Object(_) => true,
        Value::Array(items) => items.iter().any(has_names),
        _ => false,
    }
}

/// A value that text holds as JSON.
pub fn held(text: &str) -> Option<Value> {
    let text = text.trim();
    if !text.starts_with(['{', '[']) {
        return None;
    }
    serde_json::from_str(text).ok().filter(has_names)
}

/// The value at the start of the text and where it ends.
fn first(text: &str) -> Option<(Value, usize)> {
    if !text.starts_with(['{', '[']) {
        return None;
    }
    let mut values = serde_json::Deserializer::from_str(text).into_iter::<Value>();
    let value = values.next()?.ok().filter(has_names)?;
    let end = values.byte_offset();
    let rest = text[end..].lines().next().unwrap_or_default();
    rest.trim().is_empty().then_some((value, end))
}

/// The value at the start of cut JSON, and the text that is not in it.
fn begun(text: &str) -> Option<(Value, &str)> {
    let whole = text.split_once(CUT)?.0;
    if !whole.starts_with(['{', '[']) {
        return None;
    }
    let mut head = whole;
    for _ in 0..64 {
        if let Ok(value) = serde_json::from_str::<Value>(&closed(head)) {
            return has_names(&value).then(|| (value, text[head.len()..].trim_start()));
        }
        head = &head[..head.rfind(',')?];
    }
    None
}

pub fn told(text: &str) -> Vec<Told> {
    let mut told: Vec<Told> = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        let found = first(rest).map(|(value, end)| {
            let record = value.is_object() && !rest[..end].contains('\n');
            (value, end, record)
        });
        let cut = found.is_none().then(|| begun(rest)).flatten();
        if found.is_some() || cut.is_some() {
            if !plain.trim().is_empty() {
                told.push(Told::Text(plain.trim_matches('\n').into()));
            }
            plain.clear();
        }
        if let Some((value, left)) = cut {
            told.extend([Told::Fields(value), Told::Cut(left.into())]);
            break;
        }
        let end = match found {
            Some((value, end, record)) => {
                told.push(match record {
                    true => Told::Record(value),
                    false => Told::Fields(value),
                });
                end + rest[end..].find('\n').map_or(rest.len() - end, |at| at + 1)
            }
            None => {
                let end = rest.find('\n').map_or(rest.len(), |at| at + 1);
                plain.push_str(&rest[..end]);
                end
            }
        };
        rest = &rest[end..];
    }
    if !plain.trim().is_empty() {
        told.push(Told::Text(plain.trim_end().into()));
    }
    let records = told.iter().filter(|one| matches!(one, Told::Record(_)));
    if records.count() < 3 {
        for one in &mut told {
            if let Told::Record(value) = one {
                *one = Told::Fields(value.take());
            }
        }
    }
    told
}

/// Shortens what JSON holds instead of cutting it in the middle.
pub fn shorter(text: &str, room: usize) -> Option<String> {
    let (name, json) = match text.starts_with(['{', '[']) {
        true => ("", text),
        false => text.split_once('\n')?,
    };
    let value = held(json)?;
    if text.len() <= room {
        return Some(text.into());
    }
    let limits = [
        (20_000, 400),
        (8000, 100),
        (2000, 40),
        (800, 20),
        (400, 12),
        (200, 8),
        (120, 5),
        (80, 3),
        (50, 2),
    ];
    limits.into_iter().find_map(|(letters, items)| {
        let mut value = value.clone();
        shorten(&mut value, letters, items);
        let json = match json.contains('\n') {
            true => format!("{value:#}"),
            false => value.to_string(),
        };
        let whole = match name {
            "" => json,
            name => format!("{name}\n{json}"),
        };
        (whole.len() <= room).then_some(whole)
    })
}

fn shorten(value: &mut Value, letters: usize, items: usize) {
    match value {
        Value::String(text) => {
            if let Some((at, _)) = text.char_indices().nth(letters) {
                text.truncate(at);
                text.push('…');
            }
        }
        Value::Array(list) => {
            let more = list.len().saturating_sub(items);
            list.truncate(items);
            list.iter_mut().for_each(|one| shorten(one, letters, items));
            if more > 0 {
                list.push(to_user::and_more(more).into());
            }
        }
        Value::Object(fields) => {
            fields
                .values_mut()
                .for_each(|one| shorten(one, letters, items));
        }
        _ => {}
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Bold,
    Code,
}

/// Markdown as it reads, with its bold and code parts.
pub fn marked(text: &str) -> (String, Vec<(Range<usize>, Mark)>) {
    let (mut plain, mut marks) = (String::new(), Vec::new());
    for (ix, line) in text.trim().lines().enumerate() {
        if ix > 0 {
            plain.push('\n');
        }
        let body = line.trim_start();
        let heading = body.trim_start_matches('#');
        let is_heading = heading.len() < body.len() && heading.starts_with(' ');
        let begin = plain.len();
        let mut rest = match body.strip_prefix("- ").or(body.strip_prefix("* ")) {
            _ if is_heading => heading.trim_start(),
            Some(point) => {
                plain.push_str(&line[..line.len() - body.len()]);
                plain.push_str("• ");
                point
            }
            None => line,
        };
        while let Some(at) = rest.find(['*', '`']) {
            let (sign, mark) = match rest[at..].starts_with('`') {
                true => ("`", Mark::Code),
                false => ("**", Mark::Bold),
            };
            // Two stars also stand in paths and sums, such as src/**/x.
            let before = rest[..at].chars().next_back();
            let apart =
                mark == Mark::Code || !before.is_some_and(|c| c.is_alphanumeric() || c == '/');
            let inside = rest[at..].strip_prefix(sign).filter(|_| apart);
            let inside = inside.and_then(|inside| inside.split_once(sign));
            plain.push_str(&rest[..at]);
            match inside.filter(|(inside, _)| {
                let open = inside.starts_with([' ', '/']) || inside.ends_with([' ', '/']);
                !inside.is_empty() && (mark == Mark::Code || !open)
            }) {
                Some((inside, after)) => {
                    let start = plain.len();
                    plain.push_str(inside);
                    if !is_heading {
                        marks.push((start..plain.len(), mark));
                    }
                    rest = after;
                }
                None => {
                    plain.push_str(&rest[at..at + 1]);
                    rest = &rest[at + 1..];
                }
            }
        }
        plain.push_str(rest);
        if is_heading {
            marks.push((begin..plain.len(), Mark::Bold));
        }
    }
    (plain, marks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_change_is_told_by_its_lines() {
        let detail = "/a/b.py\n\n-     x = 1\n-     y = 2\n- \n-       z\n+     x = 1\n+     y = 3\n+ \n+       z";
        let (file, blocks) = change(detail).unwrap();
        assert_eq!(file, "/a/b.py");
        let told: Vec<_> = blocks.iter().map(|(s, t)| (*s, t.as_str())).collect();
        assert_eq!(
            told,
            [
                (Side::Same, "x = 1"),
                (Side::Gone, "y = 2"),
                (Side::New, "y = 3"),
                (Side::Same, "\n  z"),
            ]
        );
        let (_, added) = change("/a\n\n- \n+ yeni").unwrap();
        assert_eq!(added, [(Side::New, "yeni".to_string())]);
        let (_, removed) = change("/a\n\n- eski\n+ ").unwrap();
        assert_eq!(removed, [(Side::Gone, "eski".to_string())]);
        assert_eq!(change("/a/liste.md\n\n- süt\n- ekmek"), None);
        assert_eq!(change("/a/b.py\n\nprint(1)"), None);
        assert_eq!(change("/a/b.py"), None);
        assert_eq!(lines(detail), Some(Lines::Changed { new: 1, gone: 1 }));
        assert_eq!(lines("/a/b.py\n\nbir\n\niki"), Some(Lines::Whole(3)));
        assert_eq!(lines("/a/b.py"), None);
    }

    #[test]
    fn an_echo_is_not_told_twice() {
        assert!(says_itself("echo \"== kopya\"", "== kopya\n"));
        assert!(says_itself("echo bitti", "bitti"));
        assert!(!says_itself("echo \"kod: $?\"", "kod: 0"));
        assert!(!says_itself("ls", "ls"));
    }

    #[test]
    fn a_single_row_is_a_table_too() {
        let row = format!("ag/izin{}kume=kopya{}22h", " ".repeat(50), " ".repeat(40));
        assert_eq!(parts(&row), [(true, "ag/izin  kume=kopya  22h".into())]);
    }

    #[test]
    fn a_table_comes_closer_together() {
        let output = "bakıyorum\nNAME           TYPE        AGE\nçay            ClusterIP   2d\nuzun-bir-isim  ClusterIP   126d\nbitti";
        let told = parts(output);
        assert_eq!(told[0], (false, "bakıyorum".into()));
        let table = "NAME           TYPE       AGE\nçay            ClusterIP  2d\nuzun-bir-isim  ClusterIP  126d";
        assert_eq!(told[1], (true, table.into()));
        assert_eq!(told[2], (false, "bitti".into()));
        let code = "def a():\n    return 1\n\n        x";
        assert_eq!(parts(code), [(false, code.to_string())]);
    }

    #[test]
    fn json_is_found_between_words() {
        let fields = |json: &str| Told::Fields(serde_json::from_str(json).unwrap());
        let text = "Bitti: 0\n{\"b\": 1,\n \"a\": [2]}\nson";
        let all = [
            Told::Text("Bitti: 0".into()),
            fields(r#"{"b":1,"a":[2]}"#),
            Told::Text("son".into()),
        ];
        assert_eq!(told(text), all);
        for plain in [
            "[adım 1/2: 0]",
            "[1, 2]",
            "{'a': 1}",
            "{ok} {\"a\":1}",
            "{\"a\":1} x",
        ] {
            assert_eq!(told(plain), [Told::Text(plain.into())]);
        }
        let log = told(&"{\"a\":1}\n".repeat(3));
        assert!(log.len() == 3 && matches!(log[0], Told::Record(_)));
        let text = "{\"a\": \"bir\", \"b\": [{\"c\": 1}, {\"d\n[…]\n\"x\": 2}";
        let cut = told(text);
        let left = Told::Cut(",{\"d\n[…]\n\"x\": 2}".replace(",{", ", {"));
        assert_eq!(cut, [fields(r#"{"a":"bir","b":[{"c":1}]}"#), left]);
    }

    #[test]
    fn long_json_stays_whole() {
        let long = serde_json::json!({ "z": "ş".repeat(90_000), "a": vec![1; 900], "son": true });
        let short = shorter(&format!("sunucu/arac\n{long:#}"), 4000).unwrap();
        assert!(short.len() <= 4000);
        let (name, json) = short.split_once('\n').unwrap();
        let value = held(json).unwrap();
        assert_eq!((name, &value["son"]), ("sunucu/arac", &true.into()));
        assert_eq!(value.as_object().unwrap().keys().next().unwrap(), "z");
        assert_eq!(shorter("düz yazı", 3), None);
    }

    #[test]
    fn markdown_reads_as_words() {
        for plain in [
            "src/**/a ve src/**/b",
            "**/*.rs ve **/*.py",
            "2**3**4",
            "a ** b ** c",
        ] {
            assert_eq!(marked(plain), (plain.to_string(), vec![]));
        }
        let (text, marks) = marked("## Baş\n**Modül 1** `a*b` hazır\n- 2 * 3");
        assert_eq!(text, "Baş\nModül 1 a*b hazır\n• 2 * 3");
        let told: Vec<_> = marks
            .iter()
            .map(|(at, mark)| (&text[at.clone()], *mark))
            .collect();
        let all = [
            ("Baş", Mark::Bold),
            ("Modül 1", Mark::Bold),
            ("a*b", Mark::Code),
        ];
        assert_eq!(told, all);
    }

    #[test]
    fn a_record_is_told_in_one_line() {
        let mail =
            json!({"id": 3, "subject": "Menü  sırası\ndeğişti", "from": "web", "body_md": "uzun"});
        assert_eq!(headline(&mail), "Menü sırası değişti · web");
        let issue = json!({"id": "9", "key": "KHV-1", "fields": {
            "summary": "Sepet", "assignee": {"displayName": "Deniz"}, "status": {"name": "Sürüyor"}}});
        assert_eq!(headline(&issue), "KHV-1 · Sepet · Deniz · Sürüyor");
        assert_eq!(headline(&json!({"port": 80, "open": null})), "port 80");
    }

    #[test]
    fn no_field_is_lost_when_few_are_shown() {
        let page = json!({"expand": "x", "issues": [{"key": "A"}], "isLast": true, "next": null});
        let many = json!({"a": 1, "b": 2, "c": 3, "d": 4, "e": 5, "f": 6, "g": 7, "h": null});
        for (value, shown) in [(&page, 1), (&many, 6)] {
            let fields = value.as_object().unwrap();
            let (told, rest) = telling(fields);
            assert_eq!(told.len(), shown);
            assert_eq!(told.len() + rest.len(), fields.len());
        }
    }
}
