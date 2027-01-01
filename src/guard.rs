//! The user's own guard, the same program Claude Code asks before a command. It may say no.
use crate::agents::search_path;
use serde_json::{Value, json};
use std::{
    io::Write as _,
    path::Path,
    process::{Command, Stdio},
};

/// Why the guard stops the command; None when it may run or there is no guard.
pub fn stops(root: &Path, command: &str) -> Option<String> {
    let guard = root.join("bekci");
    if !guard.exists() {
        return None;
    }
    let mut child = crate::alone(|| {
        Command::new(&guard)
            .env("PATH", search_path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
    })
    .ok()?;
    let asked = json!({ "tool_name": "Bash", "tool_input": { "command": command } });
    let mut stdin = child.stdin.take()?;
    stdin.write_all(asked.to_string().as_bytes()).ok();
    drop(stdin);
    let said = child.wait_with_output().ok()?;
    if said.status.code() == Some(2) {
        return Some(String::from_utf8_lossy(&said.stderr).trim().into());
    }
    let answer: Value = serde_json::from_slice(&said.stdout).ok()?;
    let answer = &answer["hookSpecificOutput"];
    let why = answer["permissionDecisionReason"].as_str();
    (answer["permissionDecision"] == "deny").then(|| why.unwrap_or_default().into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt as _};

    #[test]
    fn the_users_guard_may_say_no() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(stops(dir.path(), "dök gizli"), None);
        let guard = dir.path().join("bekci");
        let script = r#"#!/bin/sh
case "$(cat)" in
  *gizli*) echo '{"hookSpecificOutput":{"permissionDecision":"deny","permissionDecisionReason":"olmaz"}}';;
  *yasak*) echo "bu da olmaz" >&2; exit 2;;
esac"#;
        fs::write(&guard, script).unwrap();
        fs::set_permissions(&guard, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(stops(dir.path(), "dök gizli").unwrap(), "olmaz");
        assert_eq!(stops(dir.path(), "yasak").unwrap(), "bu da olmaz");
        assert_eq!(stops(dir.path(), "ls"), None);
    }
}
