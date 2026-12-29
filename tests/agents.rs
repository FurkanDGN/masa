use masa::{
    agents::{self, Agents, Event, Reader, Request},
    approval,
    door::Door,
    model::{Provider, Tool},
};
use serde_json::json;
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

fn read(provider: Provider, lines: &str) -> Vec<Event> {
    let mut reader = Reader::new(provider);
    lines
        .lines()
        .flat_map(|line| reader.read(&serde_json::from_str(line).unwrap()))
        .collect()
}

fn text(text: &str) -> Event {
    Event::Text(text.into())
}

#[test]
fn reads_claude() {
    let lines = r#"{"type":"system","subtype":"init","session_id":"s1"}
{"type":"result","subtype":"success","is_error":false,"result":""}
{"type":"user","isReplay":true,"message":{"content":[{"type":"text","text":"soru"}]}}
{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}},"parent_tool_use_id":null}
{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"mer"}},"parent_tool_use_id":null}
{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"haba"}},"parent_tool_use_id":null}
{"type":"assistant","message":{"content":[{"type":"text","text":"merhaba"},{"type":"tool_use","id":"o1","name":"Read","input":{"file_path":"/a/b.rs"}}]}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"o1","content":[{"type":"text","text":"fn b"}]}]}}
{"type":"user","isReplay":true,"message":{"content":[{"type":"text","text":"bir de c"}]}}
{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}},"parent_tool_use_id":null}
{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"bitti"}},"parent_tool_use_id":null}
{"type":"result","subtype":"success","is_error":false,"result":"bitti"}"#;
    let events = read(Provider::Claude, lines);
    let reads = Event::Step {
        id: "o1".into(),
        tool: Tool::Read,
        what: "b.rs".into(),
        detail: "/a/b.rs".into(),
    };
    let output = Event::Output {
        id: "o1".into(),
        text: "fn b".into(),
        failed: false,
    };
    let expected = vec![
        Event::Session("s1".into()),
        text("mer"),
        text("haba"),
        reads,
        output,
        Event::Said("bir de c".into()),
        text("\n\nbitti"),
        Event::Done,
    ];
    assert_eq!(events, expected);
    let failed = r#"{"type":"result","subtype":"success","is_error":true,"result":"sınır doldu"}"#;
    assert_eq!(
        read(Provider::Claude, failed),
        [Event::Failed("sınır doldu".into())]
    );
}

#[test]
fn claude_waits_for_what_went_behind() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("cikti");
    std::fs::write(&file, "4242").unwrap();
    let lines = r#"{"type":"user","isReplay":true,"message":{"content":"soru"}}
{"type":"system","subtype":"task_started","task_id":"b1","tool_use_id":"t1","is_backgrounded":false}
{"type":"system","subtype":"task_updated","task_id":"b1","patch":{"is_backgrounded":true}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"moved"}]}}
{"type":"result","subtype":"success"}
{"type":"system","subtype":"task_notification","task_id":"b1","status":"completed","output_file":"DOSYA"}
{"type":"assistant","message":{"content":[]}}
{"type":"result","subtype":"success"}"#;
    let mut reader = Reader::new(Provider::Claude);
    let lines = lines.replace("DOSYA", &file.display().to_string());
    let values = lines.lines().map(|l| serde_json::from_str(l).unwrap());
    let events: Vec<_> = values
        .flat_map(|v: serde_json::Value| reader.read(&v))
        .collect();
    let output = Event::Output {
        id: "t1".into(),
        text: "4242".into(),
        failed: false,
    };
    assert_eq!(events, [Event::Behind("t1".into()), output, Event::Done]);
}

#[test]
fn reads_codex() {
    let lines = r#"{"type":"thread.started","thread_id":"t1"}
{"type":"item.completed","item":{"type":"agent_message","text":"bakıyorum"}}
{"type":"item.started","item":{"id":"i1","type":"command_execution","command":"/bin/zsh -lc 'cd /a && B=1; ls -a'"}}
{"type":"item.completed","item":{"id":"i1","type":"command_execution","aggregated_output":"yok\n","exit_code":1}}
{"type":"item.completed","item":{"type":"agent_message","text":"oldu"}}
{"type":"turn.completed","usage":{}}"#;
    let expected = vec![
        Event::Session("t1".into()),
        text("bakıyorum"),
        Event::Step {
            id: "i1".into(),
            tool: Tool::Run,
            what: "ls -a".into(),
            detail: "cd /a && B=1; ls -a".into(),
        },
        Event::Output {
            id: "i1".into(),
            text: "yok".into(),
            failed: true,
        },
        text("\n\noldu"),
        Event::Done,
    ];
    assert_eq!(read(Provider::Chatgpt, lines), expected);
}

#[test]
fn reads_gemini() {
    let lines = r#"{"event":"init","conversation_id":"c1","init":{}}
{"event":"step_update","step_update":{"step_index":0,"state":"DONE","step_type":"user_input"}}
{"event":"step_update","step_update":{"step_index":1,"state":"ACTIVE","step_type":"agent_response","text_delta":"mer"}}
{"event":"step_update","step_update":{"step_index":1,"state":"DONE","step_type":"agent_response","text_delta":"haba"}}
{"event":"step_update","step_update":{"step_index":2,"state":"ACTIVE","step_type":"tool","tool_info":{"name":"read_file","parameters":{"Path":"/a/b.rs"}}}}
{"event":"step_update","step_update":{"step_index":2,"state":"DONE","step_type":"tool","tool_info":{"name":"read_file","output":"3 satır"}}}
{"event":"step_update","step_update":{"step_index":3,"state":"ACTIVE","step_type":"agent_response","text_delta":"oldu"}}
{"event":"result","result":{"status":"SUCCESS"}}"#;
    let expected = vec![
        Event::Session("c1".into()),
        text("mer"),
        text("haba"),
        Event::Step {
            id: "2".into(),
            tool: Tool::Read,
            what: "b.rs".into(),
            detail: "/a/b.rs".into(),
        },
        Event::Output {
            id: "2".into(),
            text: "3 satır".into(),
            failed: false,
        },
        text("\n\noldu"),
        Event::Done,
    ];
    assert_eq!(read(Provider::Gemini, lines), expected);
}

fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// Claude reads an aside between two steps, and one that comes too late after its answer.
#[tokio::test]
async fn claude_hears_what_is_said_while_it_works() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("claude");
    script(
        &program,
        r#"back() { read -r line; case "$line" in *control_request*) read -r line;; esac; echo "${line%?},\"isReplay\":true}"; }
back; back
echo '{"type":"user","isReplay":true,"message":{"content":"<task-notification>\nbitti"}}'
echo '{"type":"result","subtype":"success"}'
back
echo '{"type":"result","subtype":"success"}'
sleep 20"#,
    );
    let agents = Agents {
        programs: [(Provider::Claude, program)].into(),
        root: dir.path().into(),
        door: "masa".into(),
    };
    let request = Request {
        job: "j".into(),
        provider: Provider::Claude,
        model: String::new(),
        session: None,
        system: "s".into(),
        prompt: "soru".into(),
        files: vec![],
        folder: dir.path().join("is"),
        reads: false,
    };
    let (tx, rx) = async_channel::unbounded();
    let (say, asides) = async_channel::unbounded();
    say.send("bir".into()).await.unwrap();
    say.send("iki".into()).await.unwrap();
    agents::run(agents, request, asides, tx).await;
    let mut events = Vec::new();
    while let Ok(event) = rx.recv().await {
        events.push(event);
    }
    let said = |text: &str| Event::Said(text.into());
    assert_eq!(events, [said("bir"), said("iki"), Event::Done]);
}

#[tokio::test]
async fn a_crashing_agent_reports_what_it_said() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("codex");
    script(&program, "cat > /dev/null; echo 'giriş yok' >&2; exit 1");
    let agents = Agents {
        programs: [(Provider::Chatgpt, program)].into(),
        root: dir.path().into(),
        door: "masa".into(),
    };
    let request = Request {
        job: "j".into(),
        provider: Provider::Chatgpt,
        model: String::new(),
        session: None,
        system: "s".into(),
        prompt: "p".into(),
        files: vec![],
        folder: dir.path().join("is"),
        reads: false,
    };
    let (tx, rx) = async_channel::unbounded();
    let (_say, asides) = async_channel::unbounded();
    agents::run(agents, request, asides, tx).await;
    let Event::Failed(error) = rx.recv().await.unwrap() else {
        panic!("hata bekleniyordu");
    };
    assert!(error.contains("giriş yok"), "{error}");
}

async fn answer_with(root: &Path, yes: bool) -> async_channel::Receiver<approval::Question> {
    let (tx, rx) = async_channel::unbounded();
    let (seen_tx, seen_rx) = async_channel::unbounded();
    tokio::spawn(approval::listen(root.into(), tx));
    tokio::spawn(async move {
        while let Ok(pending) = rx.recv().await {
            seen_tx.send(pending.question).await.unwrap();
            pending.reply.send(yes).unwrap();
        }
    });
    while !approval::socket(root).exists() {
        tokio::task::yield_now().await;
    }
    seen_rx
}

fn door(root: &Path) -> Door {
    Door::new(root.into(), root.into(), "is-1".into(), "Claude".into())
}

#[tokio::test]
async fn one_that_reads_changes_nothing_even_with_a_yes() {
    let dir = tempfile::tempdir().unwrap();
    let _seen = answer_with(dir.path(), true).await;
    let mut door = door(dir.path());
    door.reads = true;
    let command = json!({ "komut": "touch gitti", "neden": "deneme" });
    assert!(door.call("calistir", &command).await.is_err());
    let watch = json!({ "komut": "touch gitti", "neden": "deneme", "aralik": 60 });
    assert!(door.call("izle", &watch).await.is_err());
    assert!(!dir.path().join("gitti").exists());
}

#[tokio::test]
async fn nothing_leaves_without_a_yes() {
    let dir = tempfile::tempdir().unwrap();
    let command = json!({ "komut": "touch gitti", "neden": "deneme" });
    let gone = dir.path().join("gitti");

    assert!(door(dir.path()).call("calistir", &command).await.is_err());
    assert!(!gone.exists(), "masa kapalıyken çalıştı");

    let seen = answer_with(dir.path(), false).await;
    assert!(door(dir.path()).call("calistir", &command).await.is_err());
    assert!(!gone.exists(), "hayır denince çalıştı");
    assert_eq!(seen.recv().await.unwrap().action, "touch gitti");
}

#[tokio::test]
async fn a_yes_runs_the_command_and_long_output_is_cut() {
    let dir = tempfile::tempdir().unwrap();
    let _seen = answer_with(dir.path(), true).await;
    let command = json!({ "komut": "touch gitti; seq 1 9000", "neden": "deneme" });
    let output = door(dir.path()).call("calistir", &command).await.unwrap();
    assert!(dir.path().join("gitti").exists());
    assert!(output.starts_with("1\n2\n") && output.ends_with("9000\n"));
    assert!(output.contains("karakter atlandı") && output.len() < 9000);
}

#[tokio::test]
async fn a_changing_tool_asks_and_a_reading_one_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let server = dir.path().join("sunucu.py");
    fs::write(
        &server,
        r#"import sys, json
for line in sys.stdin:
    m = json.loads(line)
    if 'id' not in m: continue
    r = {}
    if m['method'] == 'tools/list':
        r = {'tools': [{'name': 'oku', 'annotations': {'readOnlyHint': True}}, {'name': 'yaz'}]}
    if m['method'] == 'tools/call':
        r = {'content': [{'type': 'text', 'text': m['params']['name'] + ' oldu'}]}
    print(json.dumps({'jsonrpc': '2.0', 'id': m['id'], 'result': r}), flush=True)
"#,
    )
    .unwrap();
    let servers = json!({ "defter": { "command": "python3", "args": [server] } });
    fs::write(dir.path().join("mcp.json"), servers.to_string()).unwrap();
    let seen = answer_with(dir.path(), true).await;
    let mut door = door(dir.path());
    let call = |tool: &str| json!({ "sunucu": "defter", "arac": tool, "neden": "deneme" });
    assert_eq!(door.call("cagir", &call("oku")).await.unwrap(), "oku oldu");
    assert!(seen.is_empty());
    assert_eq!(door.call("cagir", &call("yaz")).await.unwrap(), "yaz oldu");
    assert_eq!(seen.recv().await.unwrap().action, "defter/yaz {}");
}
