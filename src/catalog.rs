//! Skills and MCP servers, listed only when an agent looks for them.
use crate::mcp::Tool;
use crate::store::write_json;
use crate::texts::{to_model, to_user};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

const RESULTS: usize = 8;
const DESCRIPTION: usize = 160;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Server {
    pub command: Option<String>,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    #[serde(alias = "serverUrl")]
    pub url: Option<String>,
    pub headers: BTreeMap<String, String>,
}

impl Server {
    pub fn sign(&mut self, token: &str) {
        let headers = &mut self.headers;
        headers.insert("authorization".into(), format!("Bearer {token}"));
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Default)]
pub struct Catalog {
    root: PathBuf,
    pub skills: Vec<Skill>,
    pub servers: BTreeMap<String, Server>,
    pub tools: BTreeMap<String, Vec<Tool>>,
}

impl Catalog {
    pub fn load(root: &Path) -> Self {
        let read = |name: &str| fs::read(root.join(name)).unwrap_or_default();
        let mut skills: Vec<_> = fs::read_dir(root.join("skills"))
            .into_iter()
            .flatten()
            .filter_map(|entry| skill(&entry.ok()?.path().join("SKILL.md")))
            .collect();
        skills.sort_by(|a, b| a.name.cmp(&b.name));
        Self {
            root: root.into(),
            skills,
            servers: serde_json::from_slice(&read("mcp.json")).unwrap_or_default(),
            tools: serde_json::from_slice(&read("araclar.json")).unwrap_or_default(),
        }
    }

    /// They are known here from now on even when the file cannot be written, as in Gemini's sandbox.
    pub fn save_tools(&mut self, server: &str, tools: Vec<Tool>) -> Result<()> {
        self.tools.insert(server.into(), tools.clone());
        let path = self.root.join("araclar.json");
        // Several doors learn tools at once; each adds to what the others have written.
        let lock = path.with_extension("lock");
        let lock = fs::File::options().create(true).append(true).open(&lock);
        let lock = lock.with_context(|| to_user::not_written(&path))?;
        lock.lock()?;
        let known = fs::read(&path).unwrap_or_default();
        if let Ok(known) = serde_json::from_slice(&known) {
            self.tools = known;
            self.tools.insert(server.into(), tools);
        }
        write_json(&path, &self.tools)
    }

    /// One short line per match, best first.
    pub fn search(&self, query: &str) -> String {
        let words: Vec<String> = fold(query).split_whitespace().map(String::from).collect();
        let score = |name: &str, description: &str| {
            let (name, description) = (fold(name), fold(description));
            words
                .iter()
                .map(|w| 3 * usize::from(name.contains(w)) + usize::from(description.contains(w)))
                .sum::<usize>()
        };
        let mut found = Vec::new();
        for skill in &self.skills {
            let line = to_model::found_skill(&skill.name, &clip(&skill.description));
            found.push((score(&skill.name, &skill.description), line));
        }
        for server in self.servers.keys() {
            let tools = self.tools.get(server).map_or(&[][..], |t| t);
            let line = to_model::found_server(server, tools.len());
            found.push((score(server, ""), line));
            for tool in tools {
                let name = format!("{server} {}", tool.name);
                let line = to_model::found_tool(server, &tool.name, &clip(&tool.description));
                found.push((score(&name, &tool.description), line));
            }
        }
        found.retain(|(score, _)| *score > 0);
        found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        if found.is_empty() {
            let servers: Vec<_> = self.servers.keys().map(String::as_str).collect();
            return to_model::no_match(&servers.join(", "));
        }
        let lines: Vec<_> = found.into_iter().take(RESULTS).map(|(_, l)| l).collect();
        lines.join("\n")
    }

    pub fn open_skill(&self, name: &str) -> Option<String> {
        let skill = self.skills.iter().find(|s| s.name == name)?;
        let folder = skill.path.parent()?.display();
        let text = fs::read_to_string(&skill.path).ok()?;
        Some(to_model::skill_text(&folder, &text))
    }

    pub fn rules(&self) -> Option<String> {
        fs::read_to_string(self.root.join("kurallar.md")).ok()
    }
}

fn skill(path: &Path) -> Option<Skill> {
    let text = fs::read_to_string(path).ok()?;
    let head = text.strip_prefix("---")?.split("\n---").next()?;
    let mut lines = head.lines().peekable();
    let (mut name, mut description) = (None, String::new());
    while let Some(line) = lines.next() {
        if let Some(value) = line.strip_prefix("name:") {
            name = Some(unquote(value));
        } else if let Some(value) = line.strip_prefix("description:") {
            description = unquote(value.trim().trim_start_matches(['>', '|', '-']));
            while let Some(more) = lines.next_if(|l| l.starts_with([' ', '\t'])) {
                description.push(' ');
                description.push_str(more.trim());
            }
        }
    }
    let folder = path.parent()?.file_name()?.to_string_lossy().into_owned();
    Some(Skill {
        name: name.filter(|n| !n.is_empty()).unwrap_or(folder),
        description: description.trim().into(),
        path: path.into(),
    })
}

fn unquote(value: &str) -> String {
    value.trim().trim_matches(['"', '\'']).into()
}

fn clip(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match text.char_indices().nth(DESCRIPTION) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

/// Lower case without Turkish marks, so "sifre" finds "Şifre".
pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| match c {
            'ı' => Some('i'),
            'ş' => Some('s'),
            'ç' => Some('c'),
            'ğ' => Some('g'),
            'ü' | 'û' => Some('u'),
            'ö' => Some('o'),
            'â' => Some('a'),
            '\u{307}' => None,
            c => Some(c),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_skills_and_tools_without_turkish_marks() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("skills/gizli");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("SKILL.md"),
            "---\nname: gizli\ndescription: >\n  Şifre üretir\n  ve saklar.\n---\nGövde",
        )
        .unwrap();
        fs::write(
            dir.path().join("mcp.json"),
            r#"{"jira":{"url":"https://example.com"}}"#,
        )
        .unwrap();
        let mut catalog = Catalog::load(dir.path());
        let tool = Tool {
            name: "is_ac".into(),
            description: "Yeni iş açar".into(),
            ..Default::default()
        };
        catalog.save_tools("jira", vec![tool]).unwrap();
        let catalog = Catalog::load(dir.path());
        assert_eq!(
            catalog.search("sifre"),
            "skill gizli: Şifre üretir ve saklar."
        );
        assert!(catalog.search("jira iş").starts_with("araç jira/is_ac"));
        assert!(catalog.search("yokboyle").contains("jira"));
        assert!(catalog.open_skill("gizli").unwrap().ends_with("Gövde"));
    }
}
