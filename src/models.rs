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
            let answer = codex_talk(command, "model/list", json!({})).await?;
            Ok(chatgpt(&answer["data"]))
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
            Some(Model {
                id: m["value"].as_str()?.into(),
                name: m["displayName"].as_str()?.into(),
                own: false,
            })
        })
        .collect()
}

fn chatgpt(models: &Value) -> Vec<Model> {
    let all = models.as_array().into_iter().flatten();
    all.filter(|m| m["hidden"] != true)
        .filter_map(|m| {
            Some(Model {
                id: m["model"].as_str()?.into(),
                name: m["displayName"].as_str()?.into(),
                own: m["isDefault"] == true,
            })
        })
        .collect()
}

fn gemini(text: &str) -> Vec<Model> {
    let rows = text.lines().filter_map(|line| {
        let (id, name) = line.split_once('\t')?;
        Some(Model {
            id: id.trim().into(),
            name: name.trim().into(),
            own: false,
        })
    });
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_each_agent_offers() {
        let models = claude(&json!([
            { "value": "default", "resolvedModel": "o", "displayName": "Default" },
            { "value": "opus", "resolvedModel": "o", "displayName": "Opus" },
            { "value": "haiku", "resolvedModel": "h", "displayName": "Haiku" },
        ]));
        let ids: Vec<_> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["opus", "haiku"]);

        let models = chatgpt(&json!([
            { "model": "a", "displayName": "A", "hidden": false, "isDefault": true },
            { "model": "b", "displayName": "B", "hidden": false, "isDefault": false },
        ]));
        assert_eq!(models.len(), 2);
        assert!(models[0].own && !models[1].own);

        let models = gemini("Fetching available models...\nneon-low\tNeon (Low)\n");
        assert_eq!((models.len(), models[0].name.as_str()), (1, "Neon (Low)"));

        assert_eq!(label("claude-opus-5-6"), "Opus 5.6");
        assert_eq!(label("claude-haiku-4-5-20251001"), "Haiku 4.5");
        assert_eq!(label("opus"), "Opus");
        assert_eq!(label("neon-low"), "neon-low");
    }
}
