//! Alarms ringing on the user's servers, read from Alertmanager without any agent.
use crate::texts::to_user;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fs, path::Path, process::Stdio, time::Duration};
use tokio::process::Command;

const LIMIT: Duration = Duration::from_secs(20);
const SHORT: usize = 160;

/// `alarm.json`: the command that prints Alertmanager's list of alerts, and what agents should
/// know before looking into one.
#[derive(Deserialize)]
struct Source {
    komut: Vec<String>,
    #[serde(default)]
    talimat: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alarm {
    pub id: String,
    pub name: String,
    pub place: String,
    pub critical: bool,
    pub text: String,
    pub since: String,
}

impl Alarm {
    pub fn line(&self) -> String {
        let place = Some(&self.place).filter(|p| !p.is_empty());
        let place = place.map(|p| format!(" ({p})")).unwrap_or_default();
        format!("{}{place}, {}: {}", self.name, self.since, self.text)
    }
}

/// `None` when no source is set up on this Mac.
pub async fn ringing(root: &Path) -> Result<Option<Vec<Alarm>>> {
    let file = root.join("alarm.json");
    if !file.exists() {
        return Ok(None);
    }
    let source: Source =
        serde_json::from_slice(&fs::read(&file)?).context(to_user::ALARM_FILE_UNREADABLE)?;
    let (program, args) = source
        .komut
        .split_first()
        .context(to_user::ALARM_FILE_EMPTY)?;
    let output = Command::new(program)
        .args(args)
        .env("PATH", crate::agents::search_path())
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(LIMIT, output)
        .await
        .context(to_user::NO_REPLY_IN_TIME)??;
    if !output.status.success() {
        bail!(to_user::ALARMS_UNREADABLE);
    }
    let mut alarms = parse(&output.stdout)?;
    alarms.sort_by(|a, b| (!a.critical, &a.since, &a.id).cmp(&(!b.critical, &b.since, &b.id)));
    let draft = root.join("alarmlar.json.yeni");
    fs::write(&draft, serde_json::to_vec_pretty(&alarms)?)?;
    fs::rename(draft, root.join("alarmlar.json"))?;
    Ok(Some(alarms))
}

/// The user's own words on how to look into alarms, empty when there are none.
pub fn guide(root: &Path) -> String {
    let data = fs::read(root.join("alarm.json")).unwrap_or_default();
    serde_json::from_slice::<Source>(&data).map_or_else(|_| String::new(), |source| source.talimat)
}

/// What was ringing at the last look.
pub fn known(root: &Path) -> Vec<Alarm> {
    let data = fs::read(root.join("alarmlar.json")).unwrap_or_default();
    serde_json::from_slice(&data).unwrap_or_default()
}

fn parse(data: &[u8]) -> Result<Vec<Alarm>> {
    let list: Vec<Value> = serde_json::from_slice(data).context(to_user::ALARMS_UNCLEAR)?;
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let muted = |alert: &Value| {
        let mut receivers = alert["receivers"].as_array().into_iter().flatten();
        receivers.all(|r| r["name"].as_str().is_some_and(|n| n.ends_with("null")))
    };
    let alarms = list.iter().filter(|alert| !muted(alert)).map(|alert| {
        let (labels, notes) = (&alert["labels"], &alert["annotations"]);
        let summary = ["summary", "description", "message"]
            .into_iter()
            .map(|key| text(&notes[key]))
            .find(|t| !t.is_empty());
        let mut summary = summary.unwrap_or_else(|| text(&labels["alertname"]));
        if let Some((end, _)) = summary.char_indices().nth(SHORT) {
            summary.truncate(end);
            summary.push('…');
        }
        Alarm {
            id: text(&alert["fingerprint"]),
            name: text(&labels["alertname"]),
            place: text(&labels["namespace"]),
            critical: labels["severity"] == "critical",
            text: summary,
            since: text(&alert["startsAt"]).chars().take(16).collect(),
        }
    });
    Ok(alarms.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn real_alarms_pass_and_the_heartbeat_does_not() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(ringing(dir.path()).await.unwrap(), None);
        let list = r#"[
            {"fingerprint":"1","labels":{"alertname":"Watchdog"},"annotations":{},"startsAt":"2026-01-01T00:00:00Z","receivers":[{"name":"x/null"}]},
            {"fingerprint":"2","labels":{"alertname":"Yavas","severity":"warning"},"annotations":{"summary":"yavaş"},"startsAt":"2026-01-01T00:00:00Z","receivers":[{"name":"slack"}]},
            {"fingerprint":"3","labels":{"alertname":"Kapali","namespace":"prod","severity":"critical"},"annotations":{"description":"açılmıyor"},"startsAt":"2026-01-02T00:00:00Z","receivers":[{"name":"slack"}]}
        ]"#;
        let source =
            serde_json::json!({ "komut": ["/bin/echo", list], "talimat": "önce loga bak" });
        fs::write(dir.path().join("alarm.json"), source.to_string()).unwrap();
        assert_eq!(guide(dir.path()), "önce loga bak");
        let alarms = ringing(dir.path()).await.unwrap().unwrap();
        let names: Vec<_> = alarms.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Kapali", "Yavas"]);
        assert_eq!(
            alarms[0].line(),
            "Kapali (prod), 2026-01-02T00:00: açılmıyor"
        );
        assert_eq!(known(dir.path()), alarms);
        let source = r#"{"komut":["/usr/bin/false"]}"#;
        fs::write(dir.path().join("alarm.json"), source).unwrap();
        assert!(ringing(dir.path()).await.is_err());
    }
}
