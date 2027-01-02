use crate::agents::Agents;
use crate::limits::{claude_talk, codex_talk, helper};
use crate::model::Provider;
use crate::texts::to_user;
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::{process::Stdio, time::Duration};

const PATIENCE: Duration = Duration::from_secs(25);

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub id: String,
    pub name: String,
    /// The one the agent recommends.
    pub own: bool,
    /// From the lowest to the highest; empty when the model has no such setting.
    pub efforts: Vec<Effort>,
    pub own_effort: Option<String>,
    pub old: bool,
    /// What the faster service is called, when the model has one.
    pub fast: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Effort {
    pub level: String,
    /// Gemini offers every level as a model of its own.
    pub model: String,
}

const LEVELS: [&str; 7] = ["minimal", "low", "medium", "high", "xhigh", "max", "ultra"];
const CLAUDE_EFFORT: &str = "medium";

fn height(level: &str) -> usize {
    let known = LEVELS.iter().position(|known| *known == level);
    known.unwrap_or(LEVELS.len())
}

impl Model {
    pub fn is(&self, id: &str) -> bool {
        self.id == id || self.efforts.iter().any(|effort| effort.model == id)
    }

    /// The highest level that is not above the wanted one.
    pub fn effort(&self, wanted: &str) -> Option<&Effort> {
        let own = self.own_effort.as_deref().unwrap_or(CLAUDE_EFFORT);
        let wanted = height(if wanted.is_empty() { own } else { wanted });
        let below = self.efforts.iter().rev();
        let mut below = below.filter(|effort| height(&effort.level) <= wanted);
        below.next().or(self.efforts.first())
    }
}

fn efforts<'a>(levels: impl Iterator<Item = &'a str>, model: &str) -> Vec<Effort> {
    let mut efforts: Vec<_> = levels
        .map(|level| Effort {
            level: level.into(),
            model: model.into(),
        })
        .collect();
    efforts.sort_by_key(|effort| height(&effort.level));
    efforts
}

pub async fn read(agents: &Agents, provider: Provider) -> Result<Vec<Model>> {
    let models = tokio::time::timeout(PATIENCE, ask(agents, provider));
    let models = models.await.context(to_user::LIMITS_TOO_LATE)??;
    if models.is_empty() {
        bail!(to_user::NO_MODELS);
    }
    Ok(models)
}

async fn ask(agents: &Agents, provider: Provider) -> Result<Vec<Model>> {
    let command = helper(agents, provider)?;
    match provider {
        Provider::Claude => {
            let answer = claude_talk(command, "initialize").await?;
            Ok(claude(&answer["models"]))
        }
        Provider::Chatgpt => {
            let config = helper(agents, provider)?;
            let (answer, config) = tokio::join!(
                codex_talk(command, "model/list", json!({})),
                codex_talk(config, "config/read", json!({})),
            );
            let config = config.unwrap_or_default();
            let chosen = config["config"]["model_reasoning_effort"].as_str();
            Ok(chatgpt(&answer?["data"], chosen))
        }
        Provider::Gemini => {
            let mut command = command;
            let output = crate::output(command.arg("models").stdin(Stdio::null())).await?;
            Ok(gemini(&String::from_utf8_lossy(&output.stdout)))
        }
    }
}

/// `claude-opus-5-6` is shown as `Opus 5.6`.
pub fn label(id: &str) -> String {
    if let Some(rest) = id.strip_prefix("gpt-") {
        let words = rest.split('-').map(|word| {
            let (first, others) = word.split_at(word.len().min(1));
            first.to_uppercase() + others
        });
        return format!("GPT-{}", words.collect::<Vec<_>>().join(" "));
    }
    let alias = Some(id).filter(|id| !id.contains('-'));
    let Some(rest) = id.strip_prefix("claude-").or(alias) else {
        return id.into();
    };
    let mut parts = rest.split('-');
    let family = parts.next().unwrap_or_default();
    let version: Vec<_> = parts
        .take_while(|part| part.len() < 3 && part.parse::<u8>().is_ok())
        .collect();
    let (first, others) = family.split_at(family.len().min(1));
    let name = format!("{}{others} {}", first.to_uppercase(), version.join("."));
    name.trim_end().into()
}

fn claude(models: &Value) -> Vec<Model> {
    let all = models.as_array().into_iter().flatten();
    all.filter(|m| m["value"] != "default")
        .filter_map(|m| {
            let id = m["value"].as_str()?;
            let levels = m["supportedEffortLevels"].as_array().into_iter().flatten();
            Some(Model {
                id: id.into(),
                name: m["displayName"].as_str()?.into(),
                own: false,
                efforts: efforts(levels.filter_map(Value::as_str), id),
                own_effort: None,
                old: m["overflow"] == true,
                fast: None,
            })
        })
        .collect()
}

fn chatgpt(models: &Value, chosen: Option<&str>) -> Vec<Model> {
    let all = models.as_array().into_iter().flatten();
    let mut models: Vec<Model> = all
        .filter(|m| m["hidden"] != true)
        .filter_map(|m| {
            let id = m["model"].as_str()?;
            let levels = m["supportedReasoningEfforts"].as_array();
            let levels = levels.into_iter().flatten();
            let levels = levels.filter_map(|level| level["reasoningEffort"].as_str());
            let tiers = m["serviceTiers"].as_array().into_iter().flatten();
            let mut fast = tiers.filter(|tier| tier["name"] == "Fast");
            let fast = fast.next().and_then(|tier| tier["id"].as_str());
            let own_effort = chosen.or(m["defaultReasoningEffort"].as_str());
            Some(Model {
                id: id.into(),
                name: gpt(m["displayName"].as_str()?),
                own: m["isDefault"] == true,
                efforts: efforts(levels, id),
                own_effort: own_effort.map(String::from),
                old: false,
                fast: fast.map(String::from),
            })
        })
        .collect();
    let mut families = Vec::new();
    for model in &mut models {
        let family = model.name.rsplit(' ').next().unwrap_or_default();
        model.old = families.iter().any(|known| known == family);
        families.push(family.to_string());
    }
    models
}

/// `GPT-6.3-Astra` is shown as `GPT-6.3 Astra`.
fn gpt(name: &str) -> String {
    match name.split_once('-') {
        Some((first, rest)) => format!("{first}-{}", rest.replace('-', " ")),
        None => name.into(),
    }
}

fn gemini(text: &str) -> Vec<Model> {
    let mut models: Vec<Model> = Vec::new();
    for (id, name) in text.lines().filter_map(|line| line.split_once('\t')) {
        let (id, name) = (id.trim(), name.trim());
        let apart = name
            .strip_suffix(')')
            .and_then(|name| name.rsplit_once(" ("));
        let apart = apart.map(|(name, level)| (name, level.to_lowercase()));
        let apart = apart.filter(|(_, level)| LEVELS.contains(&level.as_str()));
        let (name, level) = match &apart {
            Some((name, level)) => (*name, Some(level.as_str())),
            None => (name, None),
        };
        let more = efforts(level.into_iter(), id);
        match models.iter_mut().find(|model| model.name == name) {
            Some(model) if level.is_some() => {
                model.efforts.extend(more);
                model.efforts.sort_by_key(|effort| height(&effort.level));
            }
            _ => models.push(Model {
                id: id.into(),
                name: name.into(),
                own: false,
                efforts: more,
                own_effort: None,
                old: false,
                fast: None,
            }),
        }
    }
    models
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_each_agent_offers() {
        let models = claude(&json!([
            { "value": "default", "resolvedModel": "o", "displayName": "Default" },
            { "value": "opus", "resolvedModel": "o", "displayName": "Opus", "supportedEffortLevels": ["low", "medium", "high", "max"] },
            { "value": "haiku", "resolvedModel": "h", "displayName": "Haiku" },
        ]));
        let ids: Vec<_> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["opus", "haiku"]);
        let level = |model: &Model, wanted| model.effort(wanted).map(|e| e.level.clone());
        assert_eq!(level(&models[0], "").as_deref(), Some("medium"));
        assert_eq!(level(&models[0], "xhigh").as_deref(), Some("high"));
        assert_eq!(level(&models[1], "high"), None);

        let models = chatgpt(
            &json!([
                { "model": "a", "displayName": "A", "hidden": false, "isDefault": true,
                  "defaultReasoningEffort": "low",
                  "supportedReasoningEfforts": [{ "reasoningEffort": "low" }, { "reasoningEffort": "high" }] },
                { "model": "b", "displayName": "B", "hidden": false, "isDefault": false },
            ]),
            Some("high"),
        );
        assert_eq!(level(&models[0], "").as_deref(), Some("high"));
        assert_eq!(models.len(), 2);
        assert!(models[0].own && !models[1].own);

        let models = gemini(
            "Fetching...\nneon-high\tNeon (High)\nneon-low\tNeon (Low)\nlead\tLead (Neon)\n",
        );
        let names: Vec<_> = models.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["Neon", "Lead (Neon)"]);
        assert!(models[0].is("neon-low") && models[1].efforts.is_empty());
        assert_eq!(models[0].effort("medium").unwrap().model, "neon-low");

        assert_eq!(label("claude-opus-5-6"), "Opus 5.6");
        assert_eq!(label("claude-haiku-4-5-20251001"), "Haiku 4.5");
        assert_eq!(label("gpt-6.3-astra"), "GPT-6.3 Astra");
        assert_eq!(gpt("GPT-6.3-Astra"), "GPT-6.3 Astra");
        assert_eq!(label("opus"), "Opus");
        assert_eq!(label("neon-low"), "neon-low");
    }
}
