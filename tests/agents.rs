use masa::{
    agents::{self, Agents, Event, Reader, Request, Team},
    approval, behind,
    board::Board,
    door::{Door, Seat},
    gemini::Talk,
    model::{Provider, Tool},
    texts::to_model,
};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, sync::Arc, time::Duration};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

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
    let full = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":42}}
{"type":"result","subtype":"success","is_error":true,"result":"limit"}"#;
    let limited = Event::Limited {
        error: "limit".into(),
        resets: Some(42),
    };
    assert_eq!(read(Provider::Claude, full), [limited]);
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
{"type":"item.completed","item":{"id":"i0","type":"reasoning","text":"Önce listele."}}
{"type":"item.started","item":{"id":"i1","type":"command_execution","command":"/bin/zsh -lc 'cd /a && B=1; ls -a'"}}
{"type":"item.completed","item":{"id":"i1","type":"command_execution","aggregated_output":"yok\n","exit_code":1}}
{"type":"item.completed","item":{"type":"agent_message","text":"oldu"}}
{"type":"turn.completed","usage":{}}"#;
    let expected = vec![
        Event::Session("t1".into()),
        text("bakıyorum"),
        Event::Thought("Önce listele.\n\n".into()),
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

fn hear(talk: &mut Talk, lines: &str) -> Vec<Event> {
    let lines = lines.lines().map(|l| serde_json::from_str(l).unwrap());
    lines.flat_map(|line: Value| talk.read(&line)).collect()
}

fn sent(talk: &mut Talk) -> Vec<Value> {
    let lines = std::mem::take(&mut talk.outbox).into_iter();
    lines.map(|l| serde_json::from_str(&l).unwrap()).collect()
}

#[test]
fn reads_gemini() {
    let mut talk = Talk::new(Path::new("/is"), None, "g-1");
    talk.say("/selam", None);
    let methods = |lines: &[Value]| {
        lines
            .iter()
            .map(|l| l["method"].to_string())
            .collect::<String>()
    };
    assert_eq!(methods(&sent(&mut talk)), r#""initialize""session/new""#);
    let opened = hear(
        &mut talk,
        r#"{"id":1,"result":{}}
{"id":2,"result":{"sessionId":"c1"}}"#,
    );
    assert_eq!(opened, [Event::Session("c1".into())]);
    let model = sent(&mut talk);
    assert_eq!(model[0]["params"]["modelId"], "g-1");
    assert_eq!(model.len(), 1, "model seçilmeden soru gitmez");
    hear(&mut talk, r#"{"id":3,"result":{}}"#);
    assert_eq!(
        sent(&mut talk)[0]["params"]["prompt"][0]["text"],
        "\n/selam"
    );

    let lines = r#"{"method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"text":"mer"},"messageId":"step-1"}}}
{"method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"text":"haba"},"messageId":"step-1"}}}
{"method":"session/update","params":{"update":{"sessionUpdate":"tool_call","toolCallId":"a","name":"edit_file","rawInput":{"Path":"/a/b.txt","Target":"armut","Replacement":"muz"}}}}
{"method":"session/update","params":{"update":{"sessionUpdate":"tool_call_update","toolCallId":"a","status":"completed","rawOutput":{}}}}
{"method":"session/update","params":{"update":{"sessionUpdate":"tool_call","toolCallId":"b","name":"run_command","rawInput":{"CommandLine":"ls","toolSummary":"Dosyalara bak"}}}}
{"method":"session/update","params":{"update":{"sessionUpdate":"tool_call_update","toolCallId":"b","status":"completed","rawOutput":{"output":"Duration: 1s\nCommand exited with code 1.\n\nCommand output:\nbir\r\nyok\r\n","exit_code":1}}}}
{"method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"text":"\n\noldu"},"messageId":"step-4"}}}
{"id":10,"result":{"stopReason":"end_turn"}}"#;
    let step = |id: &str, tool, what: &str, detail: &str| Event::Step {
        id: id.into(),
        tool,
        what: what.into(),
        detail: detail.into(),
    };
    let output = |id: &str, text: &str, failed| Event::Output {
        id: id.into(),
        text: text.into(),
        failed,
    };
    let expected = [
        text("mer"),
        text("haba"),
        step("a", Tool::Write, "b.txt", "/a/b.txt\n\n- armut\n+ muz"),
        output("a", "", false),
        step("b", Tool::Run, "Dosyalara bak", "ls"),
        output("b", "bir\nyok", true),
        text("\n\noldu"),
        Event::Done,
    ];
    assert_eq!(hear(&mut talk, lines), expected);
}

#[test]
fn gemini_is_done_when_everything_is_answered() {
    let mut talk = Talk::new(Path::new("/is"), Some("c1"), "");
    talk.say("uzun iş", None);
    hear(&mut talk, r#"{"id":2,"result":{}}"#);
    let moved = to_model::moved_behind(7);
    let moved = json!({ "method": "session/update", "params": { "update": {
        "sessionUpdate": "tool_call_update", "toolCallId": "a", "status": "completed", "rawOutput": moved,
    }}});
    assert_eq!(talk.read(&moved), [Event::Behind("a".into())]);
    talk.say("dur", Some("dur".into()));
    let end = |id: u64| json!({ "id": id, "result": { "stopReason": "end_turn" } });
    assert_eq!(talk.read(&end(10)), [Event::Said("dur".into())]);
    assert_eq!(talk.read(&end(11)), [], "arkadaki komut bitmedi");
    talk.doors().clear();
    talk.say("komut bitti", None);
    assert_eq!(talk.read(&end(12)), [Event::Done]);

    sent(&mut talk);
    let asks = json!({ "id": 5, "method": "session/request_permission", "params": {
        "options": [{ "optionId": "h", "kind": "reject_once" }, { "optionId": "e", "kind": "allow_once" }],
    }});
    talk.read(&asks);
    assert_eq!(sent(&mut talk)[0]["result"]["outcome"]["optionId"], "e");
}

#[tokio::test]
async fn gemini_hears_what_is_said_while_it_works() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("agy");
    script(
        &program,
        r#"read -r hello; read -r open; echo '{"id":2,"result":{"sessionId":"c1"}}'
read -r question
echo '{"method":"session/update","params":{"update":{"sessionUpdate":"tool_call","toolCallId":"a","name":"run_command","rawInput":{"CommandLine":"sleep 90"}}}}'
read -r aside; case "$aside" in *"kısa kes"*) ;; *) exit 1;; esac
echo '{"id":10,"result":{"stopReason":"end_turn"}}'
echo '{"method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"text":"tamam"},"messageId":"m"}}}'
echo '{"id":11,"result":{"stopReason":"end_turn"}}'
sleep 20"#,
    );
    let agents = Agents {
        programs: [(Provider::Gemini, program)].into(),
        root: dir.path().join("kök"),
        door: "masa".into(),
        run: 0,
    };
    let request = Request {
        job: "j".into(),
        provider: Provider::Gemini,
        model: String::new(),
        effort: String::new(),
        fast: None,
        session: None,
        system: "s".into(),
        prompt: "soru".into(),
        files: vec![],
        folder: dir.path().join("is"),
        reads: false,
        patience: None,
        team: Team::Alone,
    };
    let (tx, rx) = async_channel::unbounded();
    let (say, asides) = async_channel::unbounded();
    say.send("kısa kes".into()).await.unwrap();
    agents::run(agents, request, asides, tx).await;
    let mut events = Vec::new();
    while let Ok(event) = rx.recv().await {
        events.push(event);
    }
    let rest: Vec<_> = events
        .into_iter()
        .filter(|event| !matches!(event, Event::Step { .. }))
        .collect();
    let session = Event::Session("c1".into());
    let said = Event::Said("kısa kes".into());
    assert_eq!(rest, [session, said, text("tamam"), Event::Done]);
}

fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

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
        run: 0,
    };
    let request = Request {
        job: "j".into(),
        provider: Provider::Claude,
        model: String::new(),
        effort: String::new(),
        fast: None,
        session: None,
        system: "s".into(),
        prompt: "soru".into(),
        files: vec![],
        folder: dir.path().join("is"),
        reads: false,
        patience: None,
        team: Team::Alone,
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
        run: 0,
    };
    let request = Request {
        job: "j".into(),
        provider: Provider::Chatgpt,
        model: String::new(),
        effort: String::new(),
        fast: None,
        session: None,
        system: "s".into(),
        prompt: "p".into(),
        files: vec![],
        folder: dir.path().join("is"),
        reads: false,
        patience: None,
        team: Team::Alone,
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
        while let Ok(approval::Arrived::Question(pending)) = rx.recv().await {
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
async fn a_wide_scan_never_starts_unless_the_settings_let_it() {
    let dir = tempfile::tempdir().unwrap();
    let _asked = answer_with(dir.path(), true).await;
    let door = door(dir.path());
    let scan =
        json!({ "komut": "ls /private/yok; find / -maxdepth 9 -name x -quit", "neden": "a" });
    let refused = door.call("calistir", &scan).await.unwrap_err();
    assert!(refused.to_string().contains("Çalıştırılmadı"), "{refused}");
    let query = json!({ "komut": "echo psql 'select * from siparis'", "neden": "a" });
    assert!(door.call("calistir", &query).await.is_err());

    let shell = dir.path().join(masa::agents::SHELL);
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_masa"), &shell).unwrap();
    let run = |command: &str| {
        let line = format!("true && eval '{command}' < /dev/null");
        let out = std::process::Command::new(&shell).arg(line).output();
        let out = out.unwrap();
        (out.status.success(), String::from_utf8(out.stderr).unwrap())
    };
    let (ran, why) = run("find / -maxdepth 4 -name x -prune");
    assert!(!ran && why.contains("Çalıştırılmadı"), "{why}");
    assert!(run("echo selam").0);

    std::fs::write(
        dir.path().join("settings.json"),
        r#"{"stop_table_scans":false,"scan_depth":4}"#,
    )
    .unwrap();
    assert!(door.call("calistir", &query).await.is_ok());
    assert!(run("true || find / -maxdepth 4").0);
}

#[tokio::test]
async fn a_yes_runs_the_command_and_long_output_is_cut() {
    let dir = tempfile::tempdir().unwrap();
    let _seen = answer_with(dir.path(), true).await;
    let command = json!({ "komut": "touch gitti; seq 1 9000", "neden": "deneme" });
    let output = door(dir.path()).call("calistir", &command).await.unwrap();
    assert!(dir.path().join("gitti").exists());
    assert!(output.contains("1\n2\n") && output.contains("\n9000\n[adım 2/2: 0, "));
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
    let door = door(dir.path());
    let call = |tool: &str| json!({ "sunucu": "defter", "arac": tool, "neden": "deneme" });
    assert_eq!(door.call("cagir", &call("oku")).await.unwrap(), "oku oldu");
    assert!(seen.is_empty());
    assert_eq!(door.call("cagir", &call("yaz")).await.unwrap(), "yaz oldu");
    assert_eq!(seen.recv().await.unwrap().action, "defter/yaz {}");
}

#[tokio::test]
async fn a_server_stays_open_after_an_error_and_comes_back_after_it_dies() {
    let dir = tempfile::tempdir().unwrap();
    let server = dir.path().join("sunucu.py");
    fs::write(
        &server,
        r#"import sys, json, os
for line in sys.stdin:
    m = json.loads(line)
    if 'id' not in m: continue
    r = {}
    if m['method'] == 'tools/list':
        r = {'tools': [{'name': n, 'annotations': {'readOnlyHint': True}} for n in ('kim', 'hata', 'ol')]}
    if m['method'] == 'tools/call':
        name = m['params']['name']
        if name == 'ol': sys.exit(1)
        r = {'content': [{'type': 'text', 'text': str(os.getpid())}], 'isError': name == 'hata'}
    print(json.dumps({'jsonrpc': '2.0', 'id': m['id'], 'result': r}), flush=True)
"#,
    )
    .unwrap();
    let servers = json!({ "defter": { "command": "python3", "args": [server] } });
    fs::write(dir.path().join("mcp.json"), servers.to_string()).unwrap();
    let door = door(dir.path());
    let call = |tool: &str| json!({ "sunucu": "defter", "arac": tool, "neden": "deneme" });
    let first = door.call("cagir", &call("kim")).await.unwrap();
    let error = door.call("cagir", &call("hata")).await.unwrap_err();
    assert_eq!(error.to_string(), first);
    assert_eq!(door.call("cagir", &call("kim")).await.unwrap(), first);
    assert!(door.call("cagir", &call("ol")).await.is_err());
    let open = json!({ "isim": "defter" });
    assert!(door.call("ac", &open).await.unwrap().contains("kim"));
    assert_ne!(door.call("cagir", &call("kim")).await.unwrap(), first);
}

#[tokio::test]
async fn an_open_connection_gets_the_new_token() {
    let dir = tempfile::tempdir().unwrap();
    let server = dir.path().join("sunucu.py");
    fs::write(
        &server,
        r#"import json, http.server
good = 'a1'
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_POST(self):
        global good
        body = self.rfile.read(int(self.headers['content-length']))
        if self.path == '/token':
            good = 'a2'
            return self.say(200, {'access_token': good, 'expires_in': 3600})
        if self.headers['authorization'] != 'Bearer ' + good:
            return self.say(401, {})
        m = json.loads(body)
        r = {}
        if m['method'] == 'tools/list':
            r = {'tools': [{'name': 'oku', 'annotations': {'readOnlyHint': True}}]}
        if m['method'] == 'tools/call':
            r = {'content': [{'type': 'text', 'text': good}]}
        self.say(200, {'jsonrpc': '2.0', 'id': m.get('id'), 'result': r})
    def say(self, code, value):
        data = json.dumps(value).encode()
        self.send_response(code)
        self.send_header('content-length', str(len(data)))
        self.end_headers()
        self.wfile.write(data)
s = http.server.HTTPServer(('127.0.0.1', 0), H)
print(s.server_port, flush=True)
s.serve_forever()
"#,
    )
    .unwrap();
    let mut python = tokio::process::Command::new("python3")
        .arg(&server)
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(python.stdout.take().unwrap()).lines();
    let port = lines.next_line().await.unwrap().unwrap();
    let origin = format!("http://127.0.0.1:{port}");
    let servers = json!({ "defter": { "url": format!("{origin}/mcp") } });
    fs::write(dir.path().join("mcp.json"), servers.to_string()).unwrap();
    let sign_in = |expires_at: u64| {
        let login = json!({
            "access": "a1", "refresh": "r1", "client": "c1", "expires_at": expires_at,
            "token_url": format!("{origin}/token"),
        });
        let logins = json!({ "defter": login }).to_string();
        fs::write(dir.path().join("girisler.json"), logins).unwrap();
    };
    let door = door(dir.path());
    let call = json!({ "sunucu": "defter", "arac": "oku", "neden": "deneme" });
    sign_in(u64::MAX);
    assert_eq!(door.call("cagir", &call).await.unwrap(), "a1");
    sign_in(0);
    assert_eq!(door.call("cagir", &call).await.unwrap(), "a2");
}

async fn long_command(root: &Path) -> (tokio::process::Child, i32) {
    let mut kapi = tokio::process::Command::new(env!("CARGO_BIN_EXE_masa"))
        .arg("kapi")
        .env("MASA_HOME", root)
        .env("MASA_FOLDER", root)
        .env("MASA_JOB", "is-1")
        .env("MASA_AGENT", "Claude")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let ask = |id: u64, name: &str, input: serde_json::Value| {
        let params = json!({ "name": name, "arguments": input });
        json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params }).to_string()
            + "\n"
    };
    let command = json!({ "komut": "sleep 60 & echo $! > no; wait", "neden": "deneme" });
    let both = ask(1, "calistir", command) + &ask(2, "bul", json!({ "ne": "x" }));
    let stdin = kapi.stdin.as_mut().unwrap();
    stdin.write_all(both.as_bytes()).await.unwrap();
    let mut lines = BufReader::new(kapi.stdout.as_mut().unwrap()).lines();
    let line = tokio::time::timeout(Duration::from_secs(10), lines.next_line());
    let line = line.await.expect("uzun komut öbür aracı bekletti");
    let reply: serde_json::Value = serde_json::from_str(&line.unwrap().unwrap()).unwrap();
    assert_eq!(reply["id"], 2);
    for _ in 0..500 {
        let number = fs::read_to_string(root.join("no")).unwrap_or_default();
        if let Ok(number) = number.trim().parse() {
            return (kapi, number);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("komut başlamadı");
}

async fn assert_all_end(mut kapi: tokio::process::Child, command: i32) {
    let end = tokio::time::timeout(Duration::from_secs(10), kapi.wait());
    end.await.expect("kapı kapanmadı").unwrap();
    for _ in 0..500 {
        // SAFETY: signal 0 only asks whether the process is there.
        if unsafe { libc::kill(command, 0) } != 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("komut arkada kaldı");
}

#[tokio::test]
async fn commands_end_when_the_agent_leaves() {
    let dir = tempfile::tempdir().unwrap();
    let _seen = answer_with(dir.path(), true).await;
    let (mut kapi, command) = long_command(dir.path()).await;
    drop(kapi.stdin.take());
    assert_all_end(kapi, command).await;
}

#[tokio::test]
async fn commands_end_when_the_agent_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let _seen = answer_with(dir.path(), true).await;
    let (kapi, command) = long_command(dir.path()).await;
    // SAFETY: a signal to the process started above.
    unsafe { libc::kill(kapi.id().unwrap() as i32, libc::SIGTERM) };
    assert_all_end(kapi, command).await;
}

#[tokio::test]
async fn tools_open_where_nothing_can_be_written() {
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
        r = {'tools': [{'name': 'oku', 'annotations': {'readOnlyHint': True}}]}
    if m['method'] == 'tools/call':
        r = {'content': [{'type': 'text', 'text': 'oldu'}]}
    print(json.dumps({'jsonrpc': '2.0', 'id': m['id'], 'result': r}), flush=True)
"#,
    )
    .unwrap();
    let servers = json!({ "defter": { "command": "python3", "args": [server] } });
    fs::write(dir.path().join("mcp.json"), servers.to_string()).unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555)).unwrap();
    let door = door(dir.path());
    let opened = door.call("ac", &json!({ "isim": "defter" })).await;
    let call = json!({ "sunucu": "defter", "arac": "oku", "neden": "deneme" });
    let called = door.call("cagir", &call).await;
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
    assert!(opened.unwrap().contains("oku"));
    assert_eq!(called.unwrap(), "oldu");
}

fn claude_request(root: &Path) -> Request {
    Request {
        job: "is-1".into(),
        provider: Provider::Claude,
        model: String::new(),
        effort: String::new(),
        fast: None,
        session: None,
        system: "s".into(),
        prompt: "soru".into(),
        files: vec![],
        folder: root.join("is"),
        reads: false,
        patience: Some(15),
        team: Team::Alone,
    }
}

#[tokio::test]
async fn claude_hears_of_what_the_door_finished_behind_it() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("claude");
    script(
        &program,
        r#"echo "$CLAUDE_CODE_AUTO_BACKGROUND_TIMEOUT_MS" > sure
back() { read -r line; printf '%s\n' "${line%?},\"isReplay\":true}"; }
back
echo '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":[{"type":"text","text":"[arkada 42] sürüyor"}]}]}}'
echo '{"type":"result","subtype":"success"}'
back
echo "$line" > duydu
echo '{"type":"assistant","message":{"content":[]}}'
echo '{"type":"result","subtype":"success"}'
sleep 20"#,
    );
    let agents = Agents {
        programs: [(Provider::Claude, program)].into(),
        root: dir.path().into(),
        door: "masa".into(),
        run: 0,
    };
    let (tx, rx) = async_channel::unbounded();
    let (_say, asides) = async_channel::unbounded();
    let request = claude_request(dir.path());
    let run = tokio::spawn(agents::run(agents, request, asides, tx));
    assert_eq!(rx.recv().await.unwrap(), Event::Behind("t1".into()));
    let outcome = behind::Outcome {
        text: "derlendi".into(),
        failed: false,
    };
    behind::put(dir.path(), 42, &outcome).unwrap();
    let output = Event::Output {
        id: "t1".into(),
        text: "derlendi".into(),
        failed: false,
    };
    assert_eq!(rx.recv().await.unwrap(), output);
    assert_eq!(rx.recv().await.unwrap(), Event::Done);
    run.await.unwrap();
    let read = |name: &str| fs::read_to_string(dir.path().join("is").join(name)).unwrap();
    assert!(read("duydu").contains("derlendi"));
    assert_eq!(read("sure").trim(), "15000");
    assert!(behind::take(dir.path(), 42).is_none());
}

#[tokio::test]
async fn the_door_lets_go_of_a_long_command_or_when_the_user_speaks() {
    let dir = tempfile::tempdir().unwrap();
    let _seen = answer_with(dir.path(), true).await;
    let command = json!({ "komut": "sleep 2; echo bitti", "neden": "deneme" });
    let quick = json!({ "komut": "echo kısa", "neden": "deneme" });
    let mut hasty = door(dir.path());
    hasty.patience = Some(1);
    let (hasty, patient) = (Arc::new(hasty), Arc::new(door(dir.path())));

    let answer = hasty.call_or_leave("calistir", &quick).await.unwrap();
    assert_eq!(answer.trim(), "kısa");
    let speaks = async {
        tokio::time::sleep(Duration::from_millis(400)).await;
        behind::make_way(dir.path(), "is-1").unwrap();
    };
    let (long, spoken, _) = tokio::join!(
        hasty.call_or_leave("calistir", &command),
        patient.call_or_leave("calistir", &command),
        speaks,
    );
    let moved = [long.unwrap(), spoken.unwrap()].map(|answer| behind::moved(&answer).unwrap());
    let early = moved.map(|id| behind::take(dir.path(), id).is_none());
    assert_eq!(early, [true, true], "daha bitmedi");
    for id in moved {
        let mut outcome = None;
        for _ in 0..50 {
            outcome = behind::take(dir.path(), id);
            if outcome.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let outcome = outcome.unwrap();
        assert!(outcome.text.contains("bitti") && !outcome.failed);
    }
    let patient = patient.call_or_leave("calistir", &command).await.unwrap();
    assert!(patient.contains("bitti"), "ayar kapalıyken bekler");
}

#[tokio::test]
async fn a_command_that_asks_is_answered() {
    let dir = tempfile::tempdir().unwrap();
    let seen = answer_with(dir.path(), true).await;
    let door = door(dir.path());
    let command = json!({
        "komut": "read 'x?Emin misin? '; echo \"dedi: $x\"",
        "neden": "deneme",
        "soruyor": true,
    });
    let asked = door.call("calistir", &command).await.unwrap();
    assert!(asked.starts_with("Emin misin?"), "{asked}");
    let id = asked.split("[komut ").nth(1).unwrap();
    let id = id.split(' ').next().unwrap();
    let answer = json!({ "no": id, "metin": "evet" });
    let said = door.call("yaz", &answer).await.unwrap();
    assert!(said.contains("dedi: evet") && said.contains("çıkış kodu 0"));
    seen.recv().await.unwrap();
    assert!(seen.recv().await.unwrap().action.ends_with("← evet"));
    assert!(door.call("yaz", &answer).await.is_err(), "bitti");
}

#[tokio::test]
async fn agents_of_a_swarm_talk_on_the_board() {
    let dir = tempfile::tempdir().unwrap();
    let seated = |name: &str| {
        let mut door = door(dir.path());
        door.seat = Some(Seat {
            board: Board::of(dir.path(), "s1"),
            name: name.into(),
        });
        door
    };
    let (one, two) = (seated("Claude 1"), seated("Gemini 1"));
    let hello = json!({ "metin": "Ben testleri alırım", "kime": "Gemini 1" });
    let told = one.call("pano_yaz", &hello).await.unwrap();
    assert!(told.contains("#1"), "{told}");
    let read = two.call("pano_oku", &json!({})).await.unwrap();
    assert_eq!(read, "#1 Claude 1 → Gemini 1: Ben testleri alırım");
    let (waits, answers) = tokio::join!(
        async { one.call("pano_oku", &json!({ "saniye": 20 })).await },
        async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let answer = json!({ "metin": "Olur", "yanit": "#1" });
            two.call("pano_yaz", &answer).await
        }
    );
    assert!(answers.is_ok());
    assert_eq!(waits.unwrap(), "#2 Gemini 1 (#1 için): Olur");

    let add = json!({ "yap": "ekle", "is": "testler" });
    assert!(one.call("gorev", &add).await.is_ok());
    let take = json!({ "yap": "al", "no": 1 });
    assert!(one.call("gorev", &take).await.is_ok());
    let taken = two.call("gorev", &take).await.unwrap_err();
    assert!(taken.to_string().contains("Claude 1"), "{taken}");
    assert!(door(dir.path()).call("pano_yaz", &hello).await.is_err());
}

#[tokio::test]
async fn sub_agents_work_while_their_chief_goes_on() {
    let dir = tempfile::tempdir().unwrap();
    let (tx, rx) = async_channel::unbounded();
    tokio::spawn(approval::listen(dir.path().into(), tx));
    while !approval::socket(dir.path()).exists() {
        tokio::task::yield_now().await;
    }
    let mut chief = door(dir.path());
    let work = json!({ "isler": [{ "ad": "Testler", "gorev": "testleri oku", "kim": "Gemini" }] });
    let swarm = json!({ "hedef": "testleri düzelt", "claude": 2 });
    assert!(chief.call("ajan", &work).await.is_err());
    assert!(chief.call("swarm_oner", &swarm).await.is_err());
    chief.leads = true;
    assert!(chief.call("swarm_oner", &swarm).await.is_ok());
    assert!(chief.call("swarm_oner", &json!({})).await.is_err());
    let chief = Arc::new(chief);
    let told = chief.call_or_leave("ajan", &work).await.unwrap();
    let id = behind::moved(&told).unwrap();
    let Ok(approval::Arrived::Errand(sent)) = rx.recv().await else {
        panic!("iş gelmedi");
    };
    assert_eq!(sent.errand.tasks[0].agent.as_deref(), Some("Gemini"));
    sent.reply.send("iki satırlık\ncevap".into()).unwrap();
    for _ in 0..200 {
        if let Some(outcome) = behind::take(dir.path(), id) {
            assert!(!outcome.failed);
            assert_eq!(outcome.text, "iki satırlık\ncevap");
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("cevap gelmedi");
}

#[test]
fn shows_claude_thinking_and_calling_before_the_call_is_whole() {
    let lines = r#"{"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"thinking","thinking":""}}}
{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":""}}}
{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"Önce bak"}}}
{"type":"stream_event","event":{"type":"content_block_stop"}}
{"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"tool_use","id":"w","name":"Write","input":{}}}}
{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":""}}}
{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":"{\"file_path\": \"/a/b.txt\", \"con"}}}
{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":"tent\": \"bir\\niki ve \\"}}}
{"type":"stream_event","event":{"type":"content_block_stop"}}
{"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"tool_use","id":"c","name":"mcp__masa__calistir","input":{}}}}"#;
    let draft = |id: &str, tool, what: &str, detail: &str| Event::Draft {
        id: id.into(),
        tool,
        what: what.into(),
        detail: detail.into(),
    };
    let expected = [
        Event::Thought("Önce bak".into()),
        draft("w", Tool::Write, "", ""),
        draft("w", Tool::Write, "b.txt", "/a/b.txt\n\nbir\niki ve"),
        draft("c", Tool::Run, "", ""),
    ];
    assert_eq!(read(Provider::Claude, lines), expected);
}
