//! How much of each subscription is used. Asking costs nothing.
use crate::agents::{Agents, search_path};
use crate::model::Provider;
use crate::texts::to_user;
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::{process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
};

const PATIENCE: Duration = Duration::from_secs(20);
/// The programs round what they report, so a little less than all counts as full.
const FULL: u32 = 98;

#[derive(Clone, Debug, PartialEq)]
pub struct Limit {
    pub name: String,
    /// In percent.
    pub used: u32,
    /// Seconds since 1970.
    pub resets: Option<u64>,
}

/// When the limit that stopped an agent starts over: the fullest one's time.
pub fn starts_over(limits: &[Limit]) -> Option<u64> {
    let full = limits
        .iter()
        .filter(|l| l.used >= FULL && l.resets.is_some());
    full.max_by_key(|l| (l.used, l.resets))?.resets
}

/// Whether an agent's last words say that its limit has run out.
pub fn ran_out(error: &str) -> bool {
    let error = error.to_lowercase();
    let signs = [
        "usage limit",
        "hit your limit",
        "session limit",
        "weekly limit",
    ];
    let more = ["quota", "resource_exhausted", "exhausted your capacity"];
    signs.iter().chain(&more).any(|sign| error.contains(sign))
}

pub async fn read(agents: &Agents, provider: Provider) -> Result<Vec<Limit>> {
    let limits = tokio::time::timeout(PATIENCE, ask(agents, provider));
    let limits = limits.await.context(to_user::LIMITS_TOO_LATE)??;
    if limits.is_empty() {
        bail!(to_user::NO_LIMITS);
    }
    Ok(limits)
}

async fn ask(agents: &Agents, provider: Provider) -> Result<Vec<Limit>> {
    let mut command = helper(agents, provider)?;
    match provider {
        Provider::Claude => Ok(claude(&claude_talk(command, "get_usage").await?)),
        Provider::Chatgpt => {
            let answer = codex_talk(command, "account/rateLimits/read", Value::Null);
            Ok(chatgpt(&answer.await?))
        }
        Provider::Gemini => {
            let output = crate::output(command.arg("usage").stdin(Stdio::null())).await?;
            Ok(gemini(&String::from_utf8_lossy(&output.stdout)))
        }
    }
}

/// The agent's program, started only to be asked about itself.
pub(crate) fn helper(agents: &Agents, provider: Provider) -> Result<Command> {
    let program = agents.programs.get(&provider);
    let program = program.with_context(|| to_user::not_on_this_mac(provider.name()))?;
    let mut command = Command::new(program);
    command
        .current_dir(&agents.root)
        .env("PATH", search_path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    Ok(command)
}

pub(crate) async fn claude_talk(mut command: Command, what: &str) -> Result<Value> {
    command
        .args(["-p", "--input-format", "stream-json", "--verbose"])
        .args(["--output-format", "stream-json", "--strict-mcp-config"])
        .args(["--setting-sources", "project"]);
    let request = |id: &str, kind: &str| json!({ "type": "control_request", "request_id": id, "request": { "subtype": kind } });
    let mut asked = vec![request("initialize", "initialize")];
    if what != "initialize" {
        asked.push(request(what, what));
    }
    let answer = talk(command, &asked, |line| {
        line["response"]["request_id"] == what
    });
    Ok(answer.await?["response"]["response"].take())
}

pub(crate) async fn codex_talk(mut command: Command, method: &str, params: Value) -> Result<Value> {
    command.arg("app-server");
    let client = json!({ "clientInfo": { "name": "masa", "version": "1" } });
    let mut question = json!({ "id": 2, "method": method });
    if !params.is_null() {
        question["params"] = params;
    }
    let asked = [
        json!({ "id": 1, "method": "initialize", "params": client }),
        json!({ "method": "initialized" }),
        question,
    ];
    let answer = talk(command, &asked, |line| line["id"] == 2);
    Ok(answer.await?["result"].take())
}

/// Sends the lines and waits for the one that answers.
async fn talk(
    mut command: Command,
    lines: &[Value],
    answers: impl Fn(&Value) -> bool,
) -> Result<Value> {
    let mut child = crate::start(&mut command)?;
    let mut stdin = child.stdin.take().context(to_user::NO_INPUT)?;
    for line in lines {
        stdin.write_all(format!("{line}\n").as_bytes()).await?;
    }
    stdin.flush().await?;
    let mut out = BufReader::new(child.stdout.take().context(to_user::NO_OUTPUT)?).lines();
    while let Some(line) = out.next_line().await? {
        match serde_json::from_str::<Value>(&line) {
            Ok(line) if answers(&line) => return Ok(line),
            _ => {}
        }
    }
    bail!(to_user::NO_LIMITS)
}

fn percent(value: &Value) -> Option<u32> {
    value.as_f64().map(|used| used.round() as u32)
}

fn claude(usage: &Value) -> Vec<Limit> {
    let limits = usage["rate_limits"]["limits"].as_array();
    let limits = limits.into_iter().flatten().filter_map(|limit| {
        let minutes = match limit["group"].as_str()? {
            "session" => 5 * 60,
            _ => 7 * 24 * 60,
        };
        let model = limit["scope"]["model"]["display_name"].as_str();
        Some(Limit {
            name: to_user::limit(model, minutes),
            used: percent(&limit["percent"])?,
            resets: limit["resets_at"].as_str().and_then(seconds),
        })
    });
    limits.collect()
}

fn chatgpt(answer: &Value) -> Vec<Limit> {
    let sets = answer["rateLimitsByLimitId"].as_object();
    let sets = sets.into_iter().flat_map(|sets| sets.values());
    let limits = sets.flat_map(|set| {
        let windows = [&set["primary"], &set["secondary"]].into_iter();
        windows.filter_map(|window| {
            Some(Limit {
                name: to_user::limit(
                    set["limitName"].as_str(),
                    window["windowDurationMins"].as_u64()?,
                ),
                used: percent(&window["usedPercent"])?,
                resets: window["resetsAt"].as_u64(),
            })
        })
    });
    limits.collect()
}

/// Lines of: models, limit, percent left, reset time.
fn gemini(text: &str) -> Vec<Limit> {
    let limits = text.lines().filter_map(|line| {
        let mut parts = line.split('\t').map(str::trim);
        let (models, limit, left) = (parts.next()?, parts.next()?, parts.next()?);
        let minutes = match limit.contains("Hour") {
            true => 5 * 60,
            false => 7 * 24 * 60,
        };
        let left: f64 = left.strip_suffix('%')?.parse().ok()?;
        let models = models.trim_end_matches("Models").trim_end_matches("models");
        Some(Limit {
            name: to_user::limit(Some(&models.trim().replace(" and ", ", ")), minutes),
            used: (100. - left).round() as u32,
            resets: parts.next().and_then(seconds),
        })
    });
    limits.collect()
}

/// Reads a UTC time like 2026-12-29T21:40:00Z.
fn seconds(time: &str) -> Option<u64> {
    let (date, clock) = time.split_once('T')?;
    let mut date = date.split('-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (date.next()??, date.next()??, date.next()??);
    let mut clock = clock
        .get(..8)?
        .split(':')
        .map(|part| part.parse::<i64>().ok());
    let (hour, minute, second) = (clock.next()??, clock.next()??, clock.next()??);
    // Years start in March here, so a leap day comes last.
    let year = if month > 2 { year } else { year - 1 };
    let days =
        365 * year + year / 4 - year / 100 + year / 400 + (153 * ((month + 9) % 12) + 2) / 5 + day
            - 1
            - 719_468;
    u64::try_from(((days * 24 + hour) * 60 + minute) * 60 + second).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_each_agent_says() {
        let usage = json!({ "rate_limits": { "limits": [
            { "group": "session", "percent": 7, "resets_at": "2026-12-29T21:40:00+00:00", "scope": null },
            { "group": "weekly", "percent": 11.8, "resets_at": null, "scope": { "model": { "display_name": "Fable" } } },
        ]}});
        let limits = claude(&usage);
        assert_eq!(limits[0].name, "5 saatlik");
        assert_eq!((limits[0].used, limits[0].resets), (7, Some(1_798_580_400)));
        assert_eq!(limits[1].name, "Fable, haftalık");
        assert_eq!((limits[1].used, limits[1].resets), (12, None));

        let answer = json!({ "rateLimitsByLimitId": { "codex": { "limitName": null,
            "primary": { "usedPercent": 3, "windowDurationMins": 300, "resetsAt": 5 },
            "secondary": null } } });
        let five_hours = Limit {
            name: "5 saatlik".into(),
            used: 3,
            resets: Some(5),
        };
        assert_eq!(chatgpt(&answer), [five_hours]);

        let text = "Gemini Models\tWeekly Limit Remaining\t95%\t2027-01-03T13:33:58Z\n\
                    Claude and GPT models\tFive Hour Limit Remaining\t100%\t\nbaşka\n";
        let limits = gemini(text);
        assert_eq!(limits[0].name, "Gemini, haftalık");
        assert_eq!((limits[0].used, limits[0].resets), (5, Some(1_798_983_238)));
        assert_eq!(limits[1].name, "Claude, GPT, 5 saatlik");
        assert_eq!((limits[1].used, limits[1].resets), (0, None));
    }

    #[test]
    fn the_fullest_limit_tells_when_to_go_on() {
        let limit = |used, resets| Limit {
            name: String::new(),
            used,
            resets,
        };
        let both = [limit(100, Some(9)), limit(40, Some(3)), limit(100, None)];
        assert_eq!(starts_over(&both), Some(9));
        assert_eq!(starts_over(&both[1..]), None);
        assert!(ran_out(
            "You've hit your usage limit. Try again at 3:40 PM."
        ));
        assert!(!ran_out("connection reset"));
    }
}
