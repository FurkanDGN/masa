//! The models each subscription offers, as its own program lists them. Asking costs nothing.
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
    /// Empty for the one the program picks by itself.
    pub id: String,
    pub name: String,
}

pub async fn read(agents: &Agents, provider: Provider) -> Result<Vec<Model>> {
    let models = tokio::time::timeout(PATIENCE, ask(agents, provider));
    let models = models.await.context(to_user::LIMITS_TOO_LATE)??;
    if models.len() < 2 {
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

fn own_choice(name: Option<&str>) -> Model {
    Model {
        id: String::new(),
        name: to_user::own_choice(name),
    }
}

fn claude(models: &Value) -> Vec<Model> {
    let all = models.as_array().into_iter().flatten();
    let named = |model: &Value| model["displayName"].as_str().map(String::from);
    let own = all.clone().find(|m| m["value"] == "default");
    let own = own.and_then(|own| {
        let same =
            |m: &&Value| m["value"] != "default" && m["resolvedModel"] == own["resolvedModel"];
        all.clone().find(same).and_then(named)
    });
    let rest = all.filter(|m| m["value"] != "default").filter_map(|m| {
        Some(Model {
            id: m["value"].as_str()?.into(),
            name: named(m)?,
        })
    });
    std::iter::once(own_choice(own.as_deref()))
        .chain(rest)
        .collect()
}

fn chatgpt(models: &Value) -> Vec<Model> {
    let all = models.as_array().into_iter().flatten();
    let own = all.clone().find(|m| m["isDefault"] == true);
    let own = own_choice(own.and_then(|m| m["displayName"].as_str()));
    let rest = all.filter(|m| m["hidden"] != true).filter_map(|m| {
        Some(Model {
            id: m["model"].as_str()?.into(),
            name: m["displayName"].as_str()?.into(),
        })
    });
    std::iter::once(own).chain(rest).collect()
}

/// Lines of: name for the command, name for people.
fn gemini(text: &str) -> Vec<Model> {
    let rest = text.lines().filter_map(|line| {
        let (id, name) = line.split_once('\t')?;
        Some(Model {
            id: id.trim().into(),
            name: name.trim().into(),
        })
    });
    std::iter::once(own_choice(None)).chain(rest).collect()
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
        assert_eq!(ids, ["", "opus", "haiku"]);
        assert!(models[0].name.contains("Opus"));

        let models = chatgpt(&json!([
            { "model": "a", "displayName": "A", "hidden": false, "isDefault": true },
            { "model": "b", "displayName": "B", "hidden": true, "isDefault": false },
        ]));
        assert_eq!(models.len(), 2);
        assert!(models[0].name.contains('A'));

        let models = gemini("Fetching available models...\nneon-low\tNeon (Low)\n");
        assert_eq!((models.len(), models[1].name.as_str()), (2, "Neon (Low)"));
    }
}
