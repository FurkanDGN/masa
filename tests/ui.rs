extern crate gpui_kit as gpui;

use gpui_kit::{
    AppContext as _, ClipboardItem, Entity, Image, ImageFormat, Modifiers, MouseButton,
    MouseExitEvent, Pixels, Point, ScrollDelta, ScrollEvent, SystemNotificationResponse,
    TestAppContext, VisualTestContext, component::Root, point, px,
};
use masa::island::Press;
use masa::permits::{Permit, Permits};
use masa::{
    agents::Agents,
    approval::{self, Question},
    model::{AnswerStatus, Provider, Waiting, Way},
    store::Store,
    ui::{self, Backend, Menu, Workspace},
    watch::{self, Watch},
};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, time::Duration};

struct World {
    _dir: tempfile::TempDir,
    _runtime: tokio::runtime::Runtime,
    store: Store,
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    script: &str,
    installed: &[Provider],
) -> (World, Entity<Workspace>, &'a mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(gpui_kit::init);
    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (store, workspace, cx) = start(cx, dir.path(), &runtime, script, installed);
    (
        World {
            _dir: dir,
            _runtime: runtime,
            store,
        },
        workspace,
        cx,
    )
}

fn start<'a>(
    cx: &'a mut TestAppContext,
    root: &Path,
    runtime: &tokio::runtime::Runtime,
    script: &str,
    installed: &[Provider],
) -> (Store, Entity<Workspace>, &'a mut VisualTestContext) {
    let store = Store::open(root.into()).unwrap();
    let backend = Backend {
        store: store.clone(),
        agents: Agents {
            programs: installed
                .iter()
                .map(|p| (*p, program(root, script)))
                .collect(),
            root: root.into(),
            door: "masa".into(),
            run: 0,
        },
        runtime: runtime.handle().clone(),
        installed_vault: None,
    };
    let mut workspace = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| Workspace::new(backend, window, cx));
        workspace = Some(view.clone());
        Root::new(view, window, cx)
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    for _ in 0..200 {
        if root.join("kapi.sock").exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    (store, workspace.unwrap(), cx)
}

fn settle(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    // The first launch of a new binary is delayed by a macOS security check.
    for _ in 0..2000 {
        cx.run_until_parked();
        if workspace.read_with(cx, |w, _| w.jobs().iter().all(|j| !j.is_running())) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("cevap bitmedi");
}

const ANSWERS: &str = r#"cat > /dev/null
echo '{"type":"thread.started","thread_id":"t1"}'
echo '{"type":"item.completed","item":{"type":"agent_message","text":"merhaba"}}'
echo '{"type":"turn.completed"}'"#;
const ASKS: &str = r#"cat > /dev/null
echo '{"type":"thread.started","thread_id":"t1"}'
echo '{"type":"item.completed","item":{"type":"agent_message","text":"Alayım mı?\\n```secenek\\nEvet al\\nHayır\\n```"}}'
echo '{"type":"turn.completed"}'"#;
const TALKS: &str = r#"case "$*" in *acp*) ;; *) cat > /dev/null
echo '{"type":"thread.started","thread_id":"t1"}'
echo '{"type":"turn.completed"}'; exit;; esac
read -r hello; read -r open; echo '{"id":2,"result":{"sessionId":"c1"}}'
read -r question; echo '{"id":10,"result":{"stopReason":"end_turn"}}'; sleep 20"#;
const FAILS: &str = "exit 1";
const HANGS: &str = "sleep 30";

fn program(dir: &Path, script: &str) -> std::path::PathBuf {
    let path = dir.join("codex");
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[gpui_kit::test]
fn a_missing_agent_keeps_what_the_user_typed(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[]);
    cx.simulate_input("selam");
    cx.simulate_keystrokes("enter");
    workspace.read_with(cx, |w, cx| {
        assert!(w.jobs().is_empty());
        assert!(w.notice().unwrap().contains("Claude bu Mac'te bulunamadı"));
        assert_eq!(w.composer().read(cx).value().trim(), "selam");
    });
}

#[gpui_kit::test]
fn typed_question_is_answered_and_stored(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    workspace.update(cx, |w, cx| {
        w.toggle_target(Provider::Claude, cx);
        w.toggle_target(Provider::Chatgpt, cx);
    });
    cx.simulate_input("selam");
    cx.simulate_keystrokes("enter");
    settle(&workspace, cx);
    workspace.read_with(cx, |w, cx| {
        let answer = &w.jobs()[0].turns[0].answers[0];
        assert_eq!(
            (answer.text.as_str(), answer.status),
            ("merhaba", AnswerStatus::Done)
        );
        assert_eq!(w.composer().read(cx).value().as_ref(), "");
    });
    assert_eq!(
        world.store.jobs().unwrap().0[0].turns[0].answers[0].text,
        "merhaba"
    );
}

#[gpui_kit::test]
fn a_job_left_in_the_background_waits_for_the_user(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, FAILS, &[Provider::Chatgpt]);
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            assert!(w.send("arka planda".into(), vec![Provider::Chatgpt], cx));
            w.select(None, window, cx);
        })
    });
    settle(&workspace, cx);
    let id = workspace.read_with(cx, |w, _| {
        assert_eq!(w.jobs()[0].waiting(), Some(Waiting::Failed));
        w.jobs()[0].id.clone()
    });
    cx.update(|window, cx| {
        window.activate_window();
        workspace.update(cx, |w, cx| w.select(Some(id), window, cx))
    });
    cx.run_until_parked();
    workspace.read_with(cx, |w, _| assert_eq!(w.jobs()[0].waiting(), None));
}

#[gpui_kit::test]
fn stopping_keeps_the_job_and_ignores_late_text(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, HANGS, &[Provider::Chatgpt]);
    workspace.update(cx, |w, cx| {
        assert!(w.send("dur".into(), vec![Provider::Chatgpt], cx));
        w.stop("Durdur", cx);
    });
    cx.run_until_parked();
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.jobs()[0].turns.len(), 1);
        assert_eq!(
            w.jobs()[0].turns[0].answers[0].status,
            AnswerStatus::Stopped
        );
    });
}

#[gpui_kit::test]
fn a_pressed_step_stays_in_its_place(cx: &mut TestAppContext) {
    let step = |ix: usize| {
        let out = "satır\\\\n".repeat(12);
        format!(
            r#"echo '{{"type":"item.started","item":{{"id":"i{ix}","type":"command_execution","command":"ls {ix}"}}}}'
echo '{{"type":"item.completed","item":{{"id":"i{ix}","type":"command_execution","command":"ls {ix}","aggregated_output":"{out}","exit_code":0}}}}'"#
        )
    };
    let text = "uzun bir satır\\\\n\\\\n".repeat(60);
    let script = format!(
        r#"cat > /dev/null
echo '{{"type":"thread.started","thread_id":"t1"}}'
echo '{{"type":"item.completed","item":{{"type":"agent_message","text":"{text}"}}}}'
{}
sleep 20"#,
        (0..5).map(step).collect::<Vec<_>>().join("\n")
    );
    let (_world, workspace, cx) = open(cx, &script, &[Provider::Chatgpt]);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    workspace.update(cx, |w, cx| {
        assert!(w.send("bak".into(), vec![Provider::Chatgpt], cx));
    });
    for _ in 0..500 {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
        let steps = |w: &Workspace| w.jobs()[0].turns[0].answers[0].steps.len();
        if workspace.read_with(cx, |w, _| steps(w)) == 5 {
            break;
        }
    }
    for name in ["steps", "step-3", "step-1", "step-3", "step-1", "steps"] {
        redraw(&workspace, cx);
        let before = cx.debug_bounds(name).expect(name);
        press(&workspace, name, cx);
        redraw(&workspace, cx);
        let after = cx.debug_bounds(name).expect(name);
        assert_eq!(before.top(), after.top(), "{name}");
    }
    workspace.update(cx, |w, cx| w.stop("Esc", cx));
}

#[gpui_kit::test]
fn typing_moves_no_button(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    for wide in [1120., 760., 560.] {
        cx.simulate_resize(gpui_kit::size(px(wide), px(760.)));
        redraw(&workspace, cx);
        let before = ["send", "engine"].map(|name| cx.debug_bounds(name).unwrap());
        cx.simulate_input("not");
        redraw(&workspace, cx);
        let after = ["send", "engine"].map(|name| cx.debug_bounds(name).unwrap());
        assert_eq!(before, after, "{wide}");
        cx.simulate_keystrokes("backspace backspace backspace");
    }
}

#[gpui_kit::test]
fn a_parked_thought_leaves_the_current_job_alone(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    workspace.update(cx, |w, cx| {
        assert!(w.send("asıl iş".into(), vec![Provider::Chatgpt], cx));
    });
    settle(&workspace, cx);
    cx.simulate_input("sütü unutma");
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.defer_message(window, cx)));
    let parked = workspace.read_with(cx, |w, cx| {
        assert_eq!(w.composer().read(cx).value().as_ref(), "");
        let parked = w.jobs().iter().find(|j| j.is_parked()).unwrap();
        assert_eq!(parked.draft, "sütü unutma");
        assert_eq!(w.jobs().len(), 2);
        parked.id.clone()
    });
    assert_eq!(world.store.jobs().unwrap().0.len(), 2);

    cx.simulate_input("yarım");
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.select(Some(parked.clone()), window, cx))
    });
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.composer().read(cx).value().as_ref(), "sütü unutma");
        let main = w.jobs().iter().find(|j| !j.is_parked()).unwrap();
        assert_eq!(main.draft, "yarım");
    });
}

#[gpui_kit::test]
fn merging_asks_one_model_about_both_answers(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    workspace.update(cx, |w, cx| {
        assert!(w.send("soru".into(), vec![Provider::Chatgpt], cx));
    });
    settle(&workspace, cx);
    workspace.update(cx, |w, cx| {
        w.merge(
            &[Provider::Claude, Provider::Chatgpt],
            Provider::Chatgpt,
            cx,
        )
    });
    settle(&workspace, cx);
    workspace.read_with(cx, |w, _| {
        let turn = &w.jobs()[0].turns[1];
        assert_eq!(w.jobs()[0].sessions[&Provider::Chatgpt].turns, 2);
        assert!(turn.prompt.starts_with("Claude ve ChatGPT cevaplarını"));
        assert_eq!(turn.answers.len(), 1);
        assert_eq!(turn.answers[0].status, AnswerStatus::Done);
    });
}

#[gpui_kit::test]
fn a_question_waits_for_the_user_and_stopping_means_no(cx: &mut TestAppContext) {
    cx.update(ui::bind_keys);
    let (world, workspace, cx) = open(cx, HANGS, &[Provider::Chatgpt]);
    let id = workspace.update(cx, |w, cx| {
        assert!(w.send("dağıt".into(), vec![Provider::Chatgpt], cx));
        w.jobs()[0].id.clone()
    });
    let root = world.store.root().to_path_buf();
    let question = |job: &str| Question {
        job: job.into(),
        agent: "ChatGPT".into(),
        reason: "deneme".into(),
        action: "git push".into(),
        permit: Permit::Command("git push".into()),
    };
    for (job, allowed) in [(id.as_str(), true), ("maskot", false)] {
        let (root, question) = (root.clone(), question(job));
        let answer = world
            ._runtime
            .spawn(async move { approval::ask(&root, &question).await });
        for _ in 0..200 {
            cx.run_until_parked();
            if answer.is_finished() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(answer.is_finished(), "sormadan cevaplanmalı");
        assert_eq!(world._runtime.block_on(answer).unwrap(), allowed);
    }
    workspace.update(cx, |w, _| w.settings.ask_first = true);
    let ask = |action: &str, cx: &mut VisualTestContext| {
        let question = Question {
            job: id.clone(),
            agent: "ChatGPT".into(),
            reason: "deneme".into(),
            action: action.into(),
            permit: Permit::Command(action.into()),
        };
        let root = root.clone();
        let answer = world
            ._runtime
            .spawn(async move { approval::ask(&root, &question).await });
        for _ in 0..200 {
            cx.run_until_parked();
            if workspace.read_with(cx, |w, _| w.question().is_some()) {
                return answer;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("soru gelmedi");
    };
    let first = ask("git push", cx);
    workspace.update(cx, |w, cx| {
        assert_eq!(w.jobs()[0].waiting(), Some(Waiting::Asking));
        cx.notify();
    });
    cx.simulate_keystrokes("cmd-enter");
    workspace.read_with(cx, |w, _| assert_eq!(w.jobs()[0].waiting(), None));
    assert!(world._runtime.block_on(first).unwrap());
    cx.simulate_input("devam");
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.composer().read(cx).value(), "devam")
    });

    let refused = ask("git push -f", cx);
    cx.simulate_keystrokes("cmd-shift-enter");
    assert!(!world._runtime.block_on(refused).unwrap());

    let second = ask("rm -r x", cx);
    cx.simulate_keystrokes("escape");
    assert!(!world._runtime.block_on(second).unwrap());
    cx.simulate_keystrokes("escape");
    workspace.read_with(cx, |w, _| assert!(w.jobs()[0].is_running()));

    let third = ask("rm -r y", cx);
    workspace.update(cx, |w, cx| w.stop("Durdur", cx));
    assert!(!world._runtime.block_on(third).unwrap());
    workspace.read_with(cx, |w, _| assert!(!w.jobs()[0].is_running()));
}

#[gpui_kit::test]
fn a_trashed_job_can_be_taken_back(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    let id = workspace.update(cx, |w, cx| {
        assert!(w.send("bitmiş iş".into(), vec![Provider::Chatgpt], cx));
        w.jobs()[0].id.clone()
    });
    let trash = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.trash(&id, window, cx)));
        world.store.jobs().unwrap().0[0].days_left()
    };
    assert_eq!(trash(cx), None, "çalışan iş çöpe gitmemeli");
    settle(&workspace, cx);
    assert_eq!(trash(cx), Some(30));
    workspace.update(cx, |w, cx| w.restore(&id, cx));
    assert_eq!(world.store.jobs().unwrap().0[0].days_left(), None);
}

#[gpui_kit::test]
fn going_on_with_a_job_takes_its_question_away(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    let id = workspace.update(cx, |w, cx| {
        assert!(w.send("savaş soruları".into(), vec![Provider::Chatgpt], cx));
        w.jobs()[0].id.clone()
    });
    settle(&workspace, cx);
    let reminder = |text: &str, job: &str| {
        let seen = masa::model::now_millis() + 1;
        let choices = r#"[{"ad":"Devam","istek":"devam et"}]"#;
        let json =
            format!(r#"{{"soru":"{text}","secenekler":{choices},"is":"{job}","seen":{seen}}}"#);
        serde_json::from_str(&json).unwrap()
    };
    workspace.update(cx, |w, _| {
        w.follow_mut().add(reminder("Devam mı?", &id));
        w.follow_mut().add(reminder("Fatura duruyor.", ""));
        assert_eq!(w.follow_mut().current().unwrap().text, "Devam mı?");
    });
    std::thread::sleep(Duration::from_millis(5));
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.choose(0, window, cx)));
    settle(&workspace, cx);
    workspace.update(cx, |w, cx| {
        assert_eq!(w.jobs()[0].turns.len(), 2);
        assert_eq!(w.follow_mut().current().unwrap().text, "Fatura duruyor.");
        w.follow_mut().take();
        w.follow_mut().add(reminder("Devam mı?", &id));
        std::thread::sleep(Duration::from_millis(5));
        assert!(w.send("devam".into(), vec![Provider::Chatgpt], cx));
        assert!(w.follow_mut().current().is_none());
    });
    settle(&workspace, cx);
    let saved = fs::read_to_string(world.store.root().join("takip.json")).unwrap();
    assert!(saved.contains(r#""reminders": []"#), "{saved}");
}

#[gpui_kit::test]
fn pictures_and_files_go_with_the_message(cx: &mut TestAppContext) {
    cx.update(ui::bind_keys);
    let script = format!(
        "case $PWD in */takip) exit;; esac\necho \"$@\" > \"$(dirname \"$0\")/istek\"\n{ANSWERS}"
    );
    let (world, workspace, cx) = open(cx, &script, &[Provider::Chatgpt]);
    let root = world.store.root().to_path_buf();
    let note = root.join("not.txt");
    workspace.update(cx, |w, _| {
        w.settings.picks.targets = vec![Provider::Chatgpt]
    });
    fs::write(&note, "not").unwrap();
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::new(8, 8)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let picture = Image::from_bytes(ImageFormat::Png, png.into_inner());
    cx.write_to_clipboard(ClipboardItem::new_image(&picture));
    cx.simulate_keystrokes("cmd-v");
    workspace.update(cx, |w, cx| {
        w.take_in(std::slice::from_ref(&note), cx);
        w.take_in(&[root.join("yok.png")], cx);
        assert!(w.notice().unwrap().contains("eklenemedi"));
    });
    cx.simulate_input("buna bak");
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.select(None, window, cx)));
    cx.simulate_keystrokes("enter");
    settle(&workspace, cx);
    let prompt = workspace.read_with(cx, |w, _| {
        let job = &w.jobs()[0];
        assert_eq!(job.title, "buna bak");
        assert_eq!(job.turns[0].heading(), "buna bak");
        job.turns[0].prompt.clone()
    });
    let (_, files) = masa::attach::split(&prompt);
    assert_eq!(files.len(), 2, "{prompt}");
    assert_eq!(files[1], note);
    let asked = fs::read_to_string(root.join("istek")).unwrap();
    assert!(
        asked.contains(&format!("--image={}", files[0].display())),
        "{asked}"
    );
    cx.simulate_keystrokes("enter");
    workspace.read_with(cx, |w, _| assert_eq!(w.jobs()[0].turns.len(), 1));
}

#[gpui_kit::test]
fn another_job_asks_from_the_corner(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ASKS, &[Provider::Chatgpt]);
    let first = workspace.update(cx, |w, cx| {
        assert!(w.send("ekran al".into(), vec![Provider::Chatgpt], cx));
        w.jobs()[0].id.clone()
    });
    workspace.update_in(cx, |w, window, cx| {
        w.select(None, window, cx);
        assert!(w.send("başka iş".into(), vec![Provider::Chatgpt], cx));
    });
    settle(&workspace, cx);
    let here = workspace.read_with(cx, |w, _| {
        assert_eq!(w.toast(), Some(first.as_str()));
        w.selected().unwrap().to_string()
    });
    assert_ne!(here, first);

    program(world.store.root(), ANSWERS);
    let reply = workspace.read_with(cx, |w, _| w.reply_box().clone());
    cx.update(|window, cx| reply.update(cx, |state, cx| state.focus(window, cx)));
    cx.simulate_input("evet al");
    cx.simulate_keystrokes("enter");
    settle(&workspace, cx);
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.selected(), Some(here.as_str()), "ekran yerinde kalır");
        let job = w.jobs().iter().find(|j| j.id == first).unwrap();
        assert_eq!(job.turns.len(), 1);
        assert_eq!(job.turns[0].answers[0].steps[0].what, "evet al");
        assert!(job.choices().is_empty());
    });
}

#[gpui_kit::test]
fn a_chosen_model_answers_and_is_kept(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    workspace.update(cx, |w, cx| {
        w.set_model(Provider::Chatgpt, "gpt-x".into(), cx);
        assert!(w.send("selam".into(), vec![Provider::Chatgpt], cx));
        assert_eq!(w.jobs()[0].turns[0].answers[0].model, "gpt-x");
    });
    settle(&workspace, cx);
    let saved = world.store.settings().unwrap();
    assert_eq!(saved.picks.model(Provider::Chatgpt), "gpt-x");
}

#[gpui_kit::test]
fn every_chat_keeps_its_own_model(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt, Provider::Gemini]);
    let start = |model: &str, cx: &mut VisualTestContext| {
        workspace.update_in(cx, |w, window, cx| {
            w.select(None, window, cx);
            w.set_model(Provider::Chatgpt, model.into(), cx);
            assert!(w.send(model.into(), vec![Provider::Chatgpt], cx));
        });
        settle(&workspace, cx);
        workspace.read_with(cx, |w, _| w.selected().unwrap().to_string())
    };
    let first = start("gpt-a", cx);
    let second = start("gpt-b", cx);
    workspace.update(cx, |w, cx| w.set_worker(Provider::Gemini, cx));
    let shown = |id: &str, cx: &mut VisualTestContext| {
        workspace.update_in(cx, |w, window, cx| {
            w.select(Some(id.into()), window, cx);
            (w.picks().model(Provider::Chatgpt), w.picks().targets)
        })
    };
    assert_eq!(shown(&first, cx), ("gpt-a".into(), vec![Provider::Chatgpt]));
    workspace.update(cx, |w, cx| {
        w.set_model(Provider::Chatgpt, "gpt-c".into(), cx)
    });
    assert_eq!(shown(&second, cx), ("gpt-b".into(), vec![Provider::Gemini]));
    assert_eq!(shown(&first, cx).0, "gpt-c");
    workspace.update_in(cx, |w, window, cx| {
        assert!(w.send("yine".into(), w.picks().targets, cx));
        let job = w.jobs().iter().find(|job| job.id == first).unwrap();
        assert_eq!(job.turns[1].answers[0].model, "gpt-c");
        w.select(None, window, cx);
        assert_eq!(w.picks().model(Provider::Chatgpt), "gpt-b");
    });
    let saved = world.store.settings().unwrap();
    assert_eq!(saved.picks.model(Provider::Chatgpt), "gpt-b");
    settle(&workspace, cx);
}

#[gpui_kit::test]
fn a_new_chat_starts_where_the_open_one_is(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    cx.update(|_, cx| ui::bind_keys(cx));
    two_projects(&workspace, cx);
    let at = |job: usize, cx: &mut VisualTestContext| {
        workspace.update_in(cx, |w, window, cx| {
            let id = w.jobs()[job].id.clone();
            w.select(Some(id), window, cx)
        });
    };
    let begun = |cx: &mut VisualTestContext| {
        cx.simulate_keystrokes("cmd-n");
        cx.simulate_keystrokes("cmd-n");
        cx.simulate_input("fikir");
        workspace.update_in(cx, |w, window, cx| w.defer_message(window, cx));
        place(&workspace, 0, cx)[1].clone()
    };
    for (job, name) in [(1, "api"), (1, "web"), (3, "api")] {
        at(job, cx);
        assert_eq!(begun(cx), name);
    }
}

#[gpui_kit::test]
fn the_agents_stay_open_on_the_way_to_them(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    let rest = |cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| w.menu())
    };
    workspace.update(cx, |w, cx| w.point_at_button(Menu::Engine, true, cx));
    assert_eq!(rest(cx), Some(Menu::Engine));
    workspace.update(cx, |w, cx| {
        w.point_at_menu(true, cx);
        w.point_at_button(Menu::Engine, false, cx);
    });
    assert_eq!(rest(cx), Some(Menu::Engine));
    workspace.update(cx, |w, cx| w.point_at_menu(false, cx));
    assert_eq!(rest(cx), None);
}

#[gpui_kit::test]
fn a_chosen_effort_is_passed_on_and_kept(cx: &mut TestAppContext) {
    const CLAUDE: &str = r#"echo "$*" >> "$(dirname "$0")/istek"
read -r question
echo '{"type":"result","subtype":"success","result":"evet"}'"#;
    let (world, workspace, cx) = open(cx, CLAUDE, &[Provider::Claude]);
    workspace.update(cx, |w, cx| {
        w.set_effort(Provider::Claude, "xhigh".into(), cx);
        assert!(w.send("selam".into(), vec![Provider::Claude], cx));
        assert_eq!(w.jobs()[0].turns[0].answers[0].effort, "xhigh");
    });
    settle(&workspace, cx);
    let asked = fs::read_to_string(world.store.root().join("istek")).unwrap();
    assert!(asked.contains("--effort xhigh"), "{asked}");
    let saved = world.store.settings().unwrap();
    assert_eq!(saved.picks.effort(Provider::Claude), "xhigh");
}

#[gpui_kit::test]
fn the_effort_slides_and_its_menu_waits_for_a_click_elsewhere(cx: &mut TestAppContext) {
    const CLAUDE: &str = r#"read -r question
case "$question" in *initialize*) ;; *) exec sleep 60 ;; esac
echo '{"type":"control_response","response":{"request_id":"initialize","response":{"models":[{"value":"opus","displayName":"Opus 9","supportedEffortLevels":["low","medium","high"]}]}}}'
sleep 5"#;
    let (_world, workspace, cx) = open(cx, CLAUDE, &[Provider::Claude]);
    cx.update(|_, cx| ui::bind_keys(cx));
    workspace.update(cx, |w, cx| {
        assert!(w.send("uzun iş".into(), vec![Provider::Claude], cx))
    });
    let place = |cx: &mut VisualTestContext, name| {
        cx.run_until_parked();
        cx.debug_bounds(name).map(|bounds| bounds.center())
    };
    let button = place(cx, "engine").unwrap();
    cx.simulate_click(button, Modifiers::default());
    let started = std::time::Instant::now();
    while place(cx, "effort-high").is_none() {
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(20));
    }
    let high = place(cx, "effort-high").unwrap();
    cx.simulate_mouse_down(high, MouseButton::Left, Modifiers::default());
    let effort = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| w.picks().effort(Provider::Claude))
    };
    assert_eq!(effort(cx), "high");
    let low = place(cx, "effort-low").unwrap();
    cx.simulate_mouse_move(low, MouseButton::Left, Modifiers::default());
    assert_eq!(effort(cx), "low", "sürükleyince kayar");
    cx.simulate_mouse_up(low, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(point(px(300.), px(100.)), None, Modifiers::default());
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let menu = |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.menu());
    assert_eq!(menu(cx), Some(Menu::Engine));
    cx.simulate_keystrokes("escape");
    assert_eq!(menu(cx), None);
    workspace.read_with(cx, |w, _| assert!(w.jobs()[0].is_running(), "ajan durmaz"));
}

#[gpui_kit::test]
fn the_folder_button_lists_the_folders_of_every_area(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    let web = world.store.root().join("web");
    fs::create_dir(&web).unwrap();
    workspace.update(cx, |w, cx| {
        w.set_folder(web.clone(), cx);
        assert!(w.send("bir".into(), vec![Provider::Chatgpt], cx));
    });
    settle(&workspace, cx);
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.select(None, window, cx)));
    let rest = |cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| w.menu())
    };
    workspace.update(cx, |w, cx| w.point_at_button(Menu::Folders, true, cx));
    assert_eq!(rest(cx), Some(Menu::Folders));
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.folder_choices().len(), 2);
        let mut areas = w.folder_choices().iter();
        assert!(areas.any(|(_, folders)| folders.contains(&web)));
    });
    workspace.update(cx, |w, cx| {
        w.point_at_menu(true, cx);
        w.point_at_button(Menu::Folders, false, cx);
    });
    assert_eq!(rest(cx), Some(Menu::Folders));
    workspace.update(cx, |w, cx| w.choose_folder(web.clone(), cx));
    assert_eq!(rest(cx), None);
}

#[gpui_kit::test]
fn the_attach_button_lists_files_and_a_second_click_takes_one_back(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    let (full, gone) = (
        world.store.root().join("inen"),
        world.store.root().join("yok"),
    );
    fs::create_dir(&full).unwrap();
    let picture = full.join("a.png");
    for file in ["a.png", ".gizli"] {
        fs::write(full.join(file), "x").unwrap();
    }
    workspace.update(cx, |w, cx| {
        w.settings.file_folders = vec![full.clone(), gone.clone()];
        w.point_at_button(Menu::Files, true, cx);
    });
    for _ in 0..500 {
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        if workspace.read_with(cx, |w, _| w.recent_files().is_some()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    workspace.update(cx, |w, cx| {
        let files = w.recent_files().unwrap();
        let listed = files[0].1.as_ref().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0], picture);
        assert!(files[1].1.is_none());
        w.toggle_file(picture.clone(), cx);
        assert!(w.is_picked(&picture));
        w.toggle_file(picture.clone(), cx);
        assert!(!w.is_picked(&picture));
        assert_eq!(w.menu(), Some(Menu::Files));
    });
}

#[gpui_kit::test]
fn saved_answers_are_listed_and_lead_back_to_their_chat(cx: &mut TestAppContext) {
    cx.update(ui::bind_keys);
    let (_world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    workspace.update(cx, |w, cx| {
        assert!(w.send("bir".into(), vec![Provider::Chatgpt], cx));
    });
    settle(&workspace, cx);
    let vault = tempfile::tempdir().unwrap();
    let receipts = vault.path().join("receipts");
    fs::create_dir(&receipts).unwrap();
    let id = workspace.read_with(cx, |w, _| w.recents()[0].id.clone());
    let note = format!("---\n{{\"event_id\": \"masa-{id}-0-0\"}}\n---\nSoru: bir\n\nCevap\n");
    fs::write(receipts.join("x.md"), note).unwrap();
    let key = (id.clone(), 0, 0);
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.settings.vault = Some(vault.path().into());
            w.open_notes(
                Some(format!("masa-{}-{}-{}", key.0, key.1, key.2)),
                window,
                cx,
            );
            assert!(w.page_is_open());
        })
    });
    let opened = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, cx| {
            w.notes_page().unwrap().read(cx).opened().cloned()
        })
    };
    for _ in 0..500 {
        cx.run_until_parked();
        if opened(cx).is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let note = opened(cx).expect("not listelenmedi");
    assert_eq!((note.title.as_str(), note.job), ("bir", Some(id)));
    cx.simulate_keystrokes("escape");
    assert!(!workspace.read_with(cx, |w, _| w.page_is_open()));
}

#[gpui_kit::test]
fn search_also_finds_what_was_said_and_opens_that_question(cx: &mut TestAppContext) {
    cx.update(ui::bind_keys);
    let (_world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    for prompt in ["ilk soru", "kahve ısıtıcısı", "son soru"] {
        workspace.update(cx, |w, cx| {
            assert!(w.send(prompt.into(), vec![Provider::Chatgpt], cx));
        });
        settle(&workspace, cx);
    }
    let id = workspace.read_with(cx, |w, _| w.jobs()[0].id.clone());
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.select(None, window, cx)));
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("ISITICI");
    for _ in 0..500 {
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        if !workspace.read_with(cx, |w, _| w.is_searching_messages()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    workspace.read_with(cx, |w, cx| {
        let results = w.search_results(cx);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].1.unwrap().text, "kahve ısıtıcısı");
    });
    cx.simulate_keystrokes("enter");
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.selected(), Some(id.as_str()));
        assert_eq!(w.viewed_turn(), Some(1));
    });
}

#[gpui_kit::test]
fn claude_is_asked_for_a_model_and_the_one_that_answers_is_kept(cx: &mut TestAppContext) {
    const CLAUDE: &str = r#"echo "$*" >> "$(dirname "$0")/istek"
read -r question
echo '{"type":"system","subtype":"init","session_id":"s","model":"claude-opus-9-1"}'
echo '{"type":"stream_event","event":{"delta":{"text":"evet"}}}'
echo '{"type":"result","subtype":"success","result":"evet"}'"#;
    let (world, workspace, cx) = open(cx, CLAUDE, &[Provider::Claude]);
    workspace.update(cx, |w, cx| {
        assert!(w.send("selam".into(), vec![Provider::Claude], cx));
    });
    settle(&workspace, cx);
    let asked = fs::read_to_string(world.store.root().join("istek")).unwrap();
    assert!(asked.contains("--model opus"), "{asked}");
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.jobs()[0].turns[0].answers[0].model, "claude-opus-9-1");
    });
}

#[gpui_kit::test]
fn the_right_edge_opens_what_was_looked_at_last(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    for prompt in ["bir", "iki", "üç"] {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.select(None, window, cx);
                assert!(w.send(prompt.into(), vec![Provider::Chatgpt], cx));
            })
        });
        settle(&workspace, cx);
    }
    let titles = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, _| {
            let jobs = w.recents().into_iter();
            jobs.map(|j| j.title.clone()).collect::<Vec<_>>()
        })
    };
    assert_eq!(titles(cx), ["üç", "iki", "bir"]);
    let first = workspace.read_with(cx, |w, _| w.recents()[2].id.clone());
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.select(Some(first.clone()), window, cx)));
    assert_eq!(titles(cx), ["bir", "üç", "iki"]);
    assert_eq!(world.store.looked()[0], first);

    let size = cx.update(|window, _| window.viewport_size());
    let rest = |x: Pixels, cx: &mut VisualTestContext| {
        cx.simulate_mouse_move(point(x, size.height / 2.), None, Modifiers::default());
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| w.recents_open())
    };
    assert!(!rest(size.width / 2., cx));
    assert!(rest(size.width - px(20.), cx));
    assert!(
        rest(size.width - px(200.), cx),
        "listenin üstünde açık kalır"
    );
    let second = workspace.read_with(cx, |w, _| w.recents()[1].id.clone());
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.select(Some(second), window, cx)));
    assert!(rest(size.width - px(190.), cx), "tıklayınca kapanmaz");
    assert_eq!(titles(cx), ["bir", "üç", "iki"], "satırlar yerinde kalır");
    assert!(!rest(size.width / 3., cx));
}

fn out(workspace: &Entity<Workspace>, right: bool, cx: &mut VisualTestContext) {
    cx.update(|_, cx| cx.set_reduce_motion(true));
    let size = cx.update(|window, _| window.viewport_size());
    let edge = if right { size.width - px(6.) } else { px(6.) };
    for _ in 0..3 {
        cx.simulate_mouse_move(point(edge, px(300.)), None, Modifiers::none());
        cx.executor().advance_clock(Duration::from_millis(250));
        cx.run_until_parked();
    }
    std::thread::sleep(Duration::from_millis(250));
    redraw(workspace, cx);
}

fn redraw(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    for _ in 0..2 {
        workspace.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }
}

fn press(workspace: &Entity<Workspace>, name: &str, cx: &mut VisualTestContext) {
    redraw(workspace, cx);
    let at = middle(name, cx).unwrap_or_else(|| panic!("{name} ekranda yok"));
    cx.simulate_click(at, Modifiers::none());
    redraw(workspace, cx);
}

fn middle(name: &str, cx: &mut VisualTestContext) -> Option<Point<Pixels>> {
    let bounds = cx.debug_bounds(String::from(name).leak())?;
    Some(point(bounds.left() + px(60.), bounds.center().y))
}

fn groups(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> [Option<String>; 2] {
    workspace.read_with(cx, |w, _| {
        w.open_groups().map(|name| name.map(String::from))
    })
}

#[gpui_kit::test]
fn groups_come_closed_and_only_one_is_open(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[]);
    two_projects(&workspace, cx);
    for (right, side) in [(false, "Left"), (true, "Right")] {
        let (api, web) = (format!("group-{side}-api"), format!("group-{side}-web"));
        out(&workspace, right, cx);
        let name = |open: &str| {
            let open = Some(String::from(open));
            if right { [None, open] } else { [open, None] }
        };
        assert_eq!(groups(&workspace, cx), [None, None]);
        press(&workspace, &web, cx);
        assert_eq!(groups(&workspace, cx), name("web"));
        press(&workspace, &api, cx);
        assert_eq!(groups(&workspace, cx), name("api"), "öbürü kapanır");
        press(&workspace, &api, cx);
        assert_eq!(groups(&workspace, cx), [None, None]);
        press(&workspace, &api, cx);
        cx.simulate_mouse_move(point(px(600.), px(300.)), None, Modifiers::none());
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        out(&workspace, right, cx);
        assert_eq!(groups(&workspace, cx), [None, None], "liste kapalı gelir");
        cx.simulate_mouse_move(point(px(600.), px(300.)), None, Modifiers::none());
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn a_group_opens_and_closes_smoothly(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[]);
    two_projects(&workspace, cx);
    out(&workspace, false, cx);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    let top = |name: &str, cx: &mut VisualTestContext| {
        redraw(&workspace, cx);
        cx.debug_bounds(String::from(name).leak()).unwrap().top()
    };
    let (api, web) = (top("group-Left-api", cx), top("group-Left-web", cx));
    press(&workspace, "group-Left-api", cx);
    let begun = top("group-Left-web", cx);
    assert!(begun < web + px(32.), "birden açılmaz");
    std::thread::sleep(Duration::from_millis(260));
    assert_eq!(top("group-Left-web", cx), web + px(32.));
    assert_eq!(top("group-Left-api", cx), api);
    press(&workspace, "group-Left-web", cx);
    std::thread::sleep(Duration::from_millis(260));
    assert_eq!(top("group-Left-web", cx), web);
}

#[gpui_kit::test]
fn a_long_group_is_reached_to_its_end(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[]);
    cx.update(|_, cx| ui::bind_keys(cx));
    for ix in 10..70 {
        workspace.update(cx, |w, cx| w.set_folder("/yok/is/uzun".into(), cx));
        cx.simulate_input(&format!("fikir {ix}"));
        workspace.update_in(cx, |w, window, cx| w.defer_message(window, cx));
    }
    let size = cx.update(|window, _| window.viewport_size());
    for (right, side, x) in [
        (false, "Left", px(100.)),
        (true, "Right", size.width - px(100.)),
    ] {
        out(&workspace, right, cx);
        press(&workspace, &format!("group-{side}-uzun"), cx);
        for _ in 0..30 {
            cx.simulate_event(ScrollEvent {
                position: point(x, size.height / 2.),
                delta: ScrollDelta::Pixels(point(px(0.), px(-300.))),
                ..Default::default()
            });
            cx.run_until_parked();
        }
        let last = format!("row-{side}-fikir {}", if right { 10 } else { 69 });
        press(&workspace, &last, cx);
        workspace.update_in(cx, |w, window, cx| {
            let at = w
                .jobs()
                .iter()
                .find(|j| Some(j.id.as_str()) == w.selected());
            assert!(last.ends_with(&at.unwrap().title));
            w.select(None, window, cx);
        });
        cx.simulate_mouse_move(point(px(600.), px(300.)), None, Modifiers::none());
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
    cx.simulate_keystrokes("cmd-l right");
    for _ in 0..60 {
        cx.simulate_keystrokes("down");
    }
    redraw(&workspace, cx);
    let at = middle("row-Left-fikir 69", cx).unwrap();
    assert!(at.y < size.height - px(100.), "imleç görünür kalır");
}

#[gpui_kit::test]
fn the_trash_is_left_by_its_button(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[]);
    cx.update(|_, cx| ui::bind_keys(cx));
    two_projects(&workspace, cx);
    workspace.update_in(cx, |w, window, cx| {
        let id = w.jobs()[0].id.clone();
        w.trash(&id, window, cx);
    });
    out(&workspace, false, cx);
    press(&workspace, "rail-trash", cx);
    assert!(middle("row-Left-fikir", cx).is_some());
    assert!(middle("group-Left-api", cx).is_none());
    press(&workspace, "leave-trash", cx);
    assert!(middle("group-Left-api", cx).is_some());
    press(&workspace, "area-1", cx);
    workspace.read_with(cx, |w, _| assert_eq!(w.shelf().area, 1));
}

#[gpui_kit::test]
fn a_press_on_the_closed_rail_is_a_click(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[]);
    let size = cx.update(|window, _| window.viewport_size());
    let at = point(px(24.), size.height - px(26.));
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.executor().advance_clock(Duration::from_millis(60));
    cx.run_until_parked();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(workspace.read_with(cx, |w, _| w.settings_are_open()));
}

#[gpui_kit::test]
fn a_pointer_passing_by_opens_nothing(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[]);
    let size = cx.update(|window, _| window.viewport_size());
    let move_to = |x: f32, cx: &mut VisualTestContext| {
        cx.simulate_mouse_move(point(px(x), px(300.)), None, Modifiers::none());
        cx.executor().advance_clock(Duration::from_millis(30));
        cx.run_until_parked();
    };
    let wait = |cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| (w.rail_is_open(), w.recents_open()))
    };
    for x in [600., 40., 20., 2.] {
        move_to(x, cx);
        assert!(!workspace.read_with(cx, |w, _| w.rail_is_open()));
    }
    cx.simulate_event(MouseExitEvent::default());
    assert_eq!(wait(cx), (false, false));
    move_to(f32::from(size.width) - 3., cx);
    cx.simulate_event(MouseExitEvent::default());
    assert_eq!(wait(cx), (false, false));

    for x in [45., 35., 25., 15., 5.] {
        move_to(x, cx);
    }
    let open = workspace.read_with(cx, |w, _| w.rail_is_open());
    assert!(open, "kıpırdamak süreyi baştan başlatmaz");
    assert_eq!(wait(cx), (true, false));
    cx.simulate_event(MouseExitEvent::default());
    assert_eq!(wait(cx), (false, false));

    move_to(20., cx);
    assert_eq!(wait(cx), (true, false));
    cx.deactivate_window();
    assert_eq!(wait(cx), (false, false), "arkada kalınca kapanır");
    for x in [300., 20., f32::from(size.width) - 3.] {
        move_to(x, cx);
        assert_eq!(wait(cx), (false, false), "arkadayken açılmaz");
    }
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    move_to(20., cx);
    assert_eq!(wait(cx), (true, false));
}

#[gpui_kit::test]
fn only_the_first_of_several_may_write(cx: &mut TestAppContext) {
    let both = [Provider::Chatgpt, Provider::Gemini];
    let (_world, workspace, cx) = open(cx, TALKS, &both);
    let reads = |w: &Workspace, turn: usize| -> Vec<bool> {
        w.jobs()[0].turns[turn]
            .answers
            .iter()
            .map(|a| a.reads)
            .collect()
    };
    workspace.update(cx, |w, cx| assert!(w.send("bir".into(), both.to_vec(), cx)));
    settle(&workspace, cx);
    workspace.update(cx, |w, cx| {
        assert!(w.send("iki".into(), vec![Provider::Gemini], cx))
    });
    settle(&workspace, cx);
    workspace.read_with(cx, |w, _| {
        assert_eq!(reads(w, 0), [false, true]);
        assert_eq!(reads(w, 1), [false]);
    });
}

#[gpui_kit::test]
fn the_second_checks_what_the_first_has_answered(cx: &mut TestAppContext) {
    const CHECKS: &str = r#"here=$(dirname "$0")
case "$*" in *acp*) ;; *) cat > /dev/null
[ -e "$here/bozuk" ] && exit 1
echo '{"type":"thread.started","thread_id":"t1"}'
echo '{"type":"item.completed","item":{"type":"agent_message","text":"yedi elma"}}'
echo '{"type":"turn.completed"}'; exit;; esac
read -r hello; read -r open; echo '{"id":2,"result":{"sessionId":"c1"}}'
read -r question; echo "$question" > "$here/denetim"; echo '{"id":10,"result":{"stopReason":"end_turn"}}'; sleep 20"#;
    let both = [Provider::Chatgpt, Provider::Gemini];
    let (world, workspace, cx) = open(cx, CHECKS, &both);
    let root = world.store.root().to_path_buf();
    workspace.update(cx, |w, cx| {
        assert!(w.send("kaç elma".into(), both.to_vec(), cx))
    });
    settle(&workspace, cx);
    let asked = fs::read_to_string(root.join("denetim")).unwrap();
    assert!(
        asked.contains("yedi elma") && asked.contains("kaç elma"),
        "{asked}"
    );
    fs::remove_file(root.join("denetim")).unwrap();

    fs::write(root.join("bozuk"), "").unwrap();
    workspace.update(cx, |w, cx| {
        assert!(w.send("bir daha".into(), both.to_vec(), cx))
    });
    settle(&workspace, cx);
    workspace.read_with(cx, |w, _| {
        let answers = &w.jobs()[0].turns[1].answers;
        assert_eq!(answers[0].status, AnswerStatus::Failed);
        assert!(answers[1].has_not_begun(), "denetleyecek cevap yok");
    });
    assert!(!root.join("denetim").exists());

    workspace.update(cx, |w, cx| {
        w.choose_way(Way::Apart, cx);
        assert_eq!(w.picks().targets, both);
        assert!(w.send("ayrı".into(), both.to_vec(), cx))
    });
    settle(&workspace, cx);
    let asked = fs::read_to_string(root.join("denetim")).unwrap();
    assert!(asked.contains("aynı anda yanıtlıyorsun"), "{asked}");

    workspace.update(cx, |w, cx| {
        w.set_worker(Provider::Gemini, cx);
        assert_eq!(w.picks().targets, [Provider::Gemini, Provider::Chatgpt]);
    });
}

#[gpui_kit::test]
fn nothing_moves_under_the_pointer_when_agents_are_picked(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, HANGS, &Provider::ALL);
    let places = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        ["agent-Claude", "agent-ChatGPT", "agent-Gemini", "send"]
            .map(|name| cx.debug_bounds(name).unwrap())
    };
    workspace.update(cx, |w, cx| w.open_menu(Menu::Engine, cx));
    let before = places(cx);
    for step in 0..5 {
        workspace.update(cx, |w, cx| match step {
            0 => w.choose_way(Way::Checked, cx),
            1 => w.set_worker(Provider::Gemini, cx),
            2 => w.choose_way(Way::Apart, cx),
            3 => w.toggle_target(Provider::Claude, cx),
            _ => assert!(w.send("soru".into(), vec![Provider::Chatgpt], cx)),
        });
        let now = places(cx);
        for (old, new) in before.iter().zip(&now) {
            assert_eq!((old.origin.x, old.size), (new.origin.x, new.size), "{step}");
        }
    }
    workspace.update(cx, |w, cx| {
        w.stop("Esc", cx);
        w.choose_way(Way::Alone, cx);
        assert_eq!(w.picks().targets.len(), 1);
        w.toggle_target(Provider::Claude, cx);
        assert_eq!(
            w.picks().targets,
            [Provider::Claude],
            "tek ajanken yerine geçer"
        );
    });
}

#[gpui_kit::test]
fn a_refused_thing_can_be_allowed_for_good(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, HANGS, &[Provider::Chatgpt]);
    let id = workspace.update(cx, |w, cx| {
        w.settings.ask_first = true;
        assert!(w.send("dağıt".into(), vec![Provider::Chatgpt], cx));
        w.jobs()[0].id.clone()
    });
    let push = Permit::Tool("git/push".into());
    let ask = |no: bool, cx: &mut VisualTestContext| {
        let question = Question {
            job: id.clone(),
            agent: "ChatGPT".into(),
            reason: "deneme".into(),
            action: "git/push {}".into(),
            permit: push.clone(),
        };
        let root = world.store.root().to_path_buf();
        let answer = world
            ._runtime
            .spawn(async move { approval::ask(&root, &question).await });
        for _ in 0..200 {
            cx.run_until_parked();
            if answer.is_finished() {
                break;
            }
            if no && workspace.read_with(cx, |w, _| w.question().is_some()) {
                workspace.update(cx, |w, cx| w.answer_question(false, cx));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(answer.is_finished());
        world._runtime.block_on(answer).unwrap()
    };
    assert!(!ask(true, cx));
    workspace.update(cx, |w, cx| {
        assert_eq!(w.permits().refused[0].permit, push);
        w.allow_for_good(&push, true, cx);
        assert!(w.permits().refused.is_empty());
    });
    assert!(ask(false, cx));
    assert!(Permits::load(world.store.root()).allows(&push));
}

#[gpui_kit::test]
fn a_press_in_the_menu_bar_answers_only_what_it_showed(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ASKS, &[Provider::Chatgpt]);
    workspace.update(cx, |w, cx| {
        assert!(w.island().is_none());
        assert!(w.send("dağıt".into(), vec![Provider::Chatgpt], cx));
        assert_eq!(w.island().unwrap().working, 1);
    });
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.select(None, window, cx)));
    settle(&workspace, cx);
    let shown = workspace.read_with(cx, |w, _| w.island().unwrap());
    let question = shown.question.unwrap();
    let mut press = Press {
        kind: question.kind.into(),
        job: question.job.clone(),
        value: question.choices[0].clone(),
        token: "eski".into(),
    };
    let running =
        |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.jobs()[0].is_running());
    let late = press.clone();
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.pressed(late, window, cx)));
    assert!(!running(cx));
    press.token = question.token;
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.pressed(press, window, cx)));
    assert!(running(cx));
}

#[gpui_kit::test]
fn going_on_tells_the_agent_what_it_missed(cx: &mut TestAppContext) {
    const KEEPS: &str = r#"case $PWD in */takip) exit;; esac
cat > "$(dirname "$0")/okunan"
echo '{"type":"thread.started","thread_id":"t1"}'
echo '{"type":"turn.completed"}'"#;
    let (world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    let id = workspace.update(cx, |w, cx| {
        assert!(w.send("ilk soru".into(), vec![Provider::Chatgpt], cx));
        w.jobs()[0].id.clone()
    });
    settle(&workspace, cx);
    program(world.store.root(), KEEPS);
    let read = || fs::read_to_string(world.store.root().join("okunan")).unwrap();
    workspace.update(cx, |w, cx| {
        assert!(w.reply_in(&id, None, "evet".into(), cx))
    });
    settle(&workspace, cx);
    assert!(!read().contains("ilk soru") && read().contains("evet"));

    workspace.update(cx, |w, cx| {
        w.forget_seen(&id);
        assert!(w.reply_in(&id, None, "hayır".into(), cx));
    });
    settle(&workspace, cx);
    assert!(read().contains("ilk soru") && read().contains("hayır"));

    let mail = Watch {
        id: "7".into(),
        job: id.clone(),
        agent: Provider::Chatgpt,
        reason: "mail bekliyorum".into(),
        folder: world.store.root().into(),
        command: None,
        every: None,
        at: Some("09:00".into()),
        repeat: false,
        due: u64::MAX,
        limit: false,
        started: false,
        found: None,
    };
    mail.add(world.store.root()).unwrap();
    workspace.update(cx, |w, cx| {
        w.watch(cx);
        w.stop_watching("7", cx);
        assert!(w.reply_in(&id, None, "sonra".into(), cx));
    });
    settle(&workspace, cx);
    assert!(read().contains("kapattı") && read().contains("mail bekliyorum"));
    workspace.read_with(cx, |w, _| assert!(w.jobs()[0].untold.is_empty()));
}

#[gpui_kit::test]
fn the_helper_talks_and_offers_the_job(cx: &mut TestAppContext) {
    const TALKS: &str = r#"cat > /dev/null
echo '{"type":"thread.started","thread_id":"t1"}'
echo '{"type":"item.completed","item":{"type":"agent_message","text":"Mail bekliyor.\\n{\\"secenekler\\":[{\\"ad\\":\\"Aç\\",\\"is\\":\\"ORADA\\"}],\\"hatirlat\\":{\\"ne\\":\\"maile bak\\",\\"dakika\\":0}}"}}'
echo '{"type":"turn.completed"}'"#;
    let (world, workspace, cx) = open(cx, TALKS, &[Provider::Chatgpt]);
    cx.update(|_, cx| ui::bind_keys(cx));
    let id = workspace.update(cx, |w, cx| {
        assert!(w.send("mailleri izle".into(), vec![Provider::Chatgpt], cx));
        w.jobs()[0].id.clone()
    });
    settle(&workspace, cx);
    let script = TALKS.replace("ORADA", &id);
    program(world.store.root(), &script);
    cx.simulate_keystrokes("cmd-g");
    cx.simulate_input("ne vardı");
    cx.simulate_keystrokes("enter");
    for _ in 0..100 {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
        if workspace.read_with(cx, |w, _| w.offers()) > 0 {
            break;
        }
    }
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.talked(), [(true, "ne vardı"), (false, "Mail bekliyor.")]);
        assert_eq!(w.jobs().len(), 1, "maskotla konuşmak sohbet açmaz");
        assert_eq!(w.reminder(), Some("maile bak"));
        assert!(w.talk_box().read(cx).value().is_empty());
    });
    workspace.update_in(cx, |w, window, cx| w.take_offer(0, window, cx));
    workspace.read_with(cx, |w, _| assert_eq!(w.selected(), Some(id.as_str())));
}

#[gpui_kit::test]
fn an_order_to_the_helper_starts_at_once(cx: &mut TestAppContext) {
    const TALKS: &str = r#"cat > /dev/null
echo '{"type":"thread.started","thread_id":"t1"}'
echo '{"type":"item.completed","item":{"type":"agent_message","text":"Mail bekliyor.\\n{\\"secenekler\\":[{\\"ad\\":\\"Aç\\",\\"is\\":\\"ORADA\\",\\"istek\\":\\"commit at\\",\\"klasor\\":\\"/usr\\"}],\\"hemen\\":true,\\"hatirlat\\":{\\"ne\\":\\"maile bak\\",\\"dakika\\":0}}"}}'
echo '{"type":"turn.completed"}'"#;
    let (world, workspace, cx) = open(cx, TALKS, &[Provider::Chatgpt]);
    cx.update(|_, cx| ui::bind_keys(cx));
    let id = workspace.update(cx, |w, cx| {
        assert!(w.send("mailleri izle".into(), vec![Provider::Chatgpt], cx));
        w.jobs()[0].id.clone()
    });
    settle(&workspace, cx);
    let script = TALKS.replace("ORADA", "");
    program(world.store.root(), &script);
    cx.simulate_keystrokes("cmd-g");
    cx.simulate_input("ne vardı");
    cx.simulate_keystrokes("enter");
    for _ in 0..100 {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
        if workspace.read_with(cx, |w, _| w.jobs().len() == 2) {
            break;
        }
    }
    workspace.read_with(cx, |w, _| {
        let new = w.jobs().iter().find(|j| j.id != id).unwrap();
        assert_eq!(w.selected(), Some(new.id.as_str()));
        assert_eq!(new.turns[0].prompt, "commit at");
        assert_eq!(new.folder.as_deref(), Some(Path::new("/usr")));
    });
}

#[gpui_kit::test]
fn a_watch_wakes_the_agent_in_its_own_job(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    let root = world.store.root().to_path_buf();
    let id = workspace.update(cx, |w, cx| {
        assert!(w.send("mailleri izle".into(), vec![Provider::Chatgpt], cx));
        w.jobs()[0].id.clone()
    });
    settle(&workspace, cx);
    let mail = Watch {
        id: "1".into(),
        job: id,
        agent: Provider::Chatgpt,
        reason: "mail bekliyorum".into(),
        folder: root.clone(),
        command: Some("cat mail".into()),
        every: Some(600),
        at: None,
        repeat: false,
        due: 0,
        limit: false,
        started: false,
        found: None,
    };
    mail.add(&root).unwrap();
    let look = |cx: &mut VisualTestContext| {
        for _ in 0..40 {
            workspace.update(cx, |w, cx| w.watch(cx));
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(10));
        }
        settle(&workspace, cx);
    };
    look(cx);
    workspace.read_with(cx, |w, _| {
        assert!(w.jobs()[0].turns[0].answers[0].steps.is_empty())
    });
    assert!(watch::all(&root)[0].due > 0);

    fs::write(root.join("mail"), "yeni mail").unwrap();
    mail.update(&root).unwrap();
    look(cx);
    workspace.read_with(cx, |w, _| {
        let turns = &w.jobs()[0].turns;
        assert_eq!(turns.len(), 1);
        let answer = &turns[0].answers[0];
        assert_eq!(answer.steps[0].what, "Gerçekleşti: mail bekliyorum");
        assert_eq!(answer.steps[0].output, "yeni mail");
        assert_eq!(answer.text, "merhaba\n\nmerhaba");
    });
    assert!(watch::all(&root).is_empty());
}

#[gpui_kit::test]
fn the_helpers_question_becomes_a_job(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    let reminder =
        r#"{"soru":"PR duruyor. Bakayım mı?","secenekler":[{"ad":"Bak","istek":"PR'a bak"}]}"#;
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.follow_mut().add(serde_json::from_str(reminder).unwrap());
            w.choose(0, window, cx);
            assert!(w.follow_mut().current().is_none());
        })
    });
    settle(&workspace, cx);
    workspace.read_with(cx, |w, _| {
        let prompt = &w.jobs()[0].turns[0].prompt;
        assert!(prompt.starts_with("PR'a bak"));
        assert!(prompt.contains("PR duruyor"));
    });
}

#[gpui_kit::test]
fn what_is_said_meanwhile_goes_next_and_steps_are_kept(cx: &mut TestAppContext) {
    let steps = r#"echo '{"type":"item.started","item":{"id":"i1","type":"command_execution","command":"ls"}}'
echo '{"type":"item.completed","item":{"id":"i1","type":"command_execution","aggregated_output":"a.rs","exit_code":0}}'"#;
    let script = format!("sleep 1\n{steps}\n{ANSWERS}");
    let (world, workspace, cx) = open(cx, &script, &[Provider::Chatgpt]);
    workspace.update(cx, |w, cx| {
        assert!(w.send("ilk".into(), vec![Provider::Chatgpt], cx));
        assert!(w.send("bir de bu".into(), vec![Provider::Chatgpt], cx));
        assert!(w.send("bir de şu".into(), vec![Provider::Chatgpt], cx));
        assert_eq!(w.jobs()[0].turns.len(), 1);
        assert_eq!(w.jobs()[0].queue.len(), 2);
    });
    settle(&workspace, cx);
    let job = workspace.read_with(cx, |w, _| w.jobs()[0].clone());
    assert_eq!(job.turns.len(), 1, "araya girmek yeni bölüm açmaz");
    assert!(job.queue.is_empty());
    let answer = &job.turns[0].answers[0];
    let steps: Vec<_> = answer.steps.iter().map(|s| s.what.as_str()).collect();
    assert_eq!(steps, ["ls", "bir de bu", "bir de şu", "ls"]);
    assert_eq!(answer.steps[0].output, "a.rs");
    assert_eq!(answer.text, "merhaba\n\nmerhaba");
    assert_eq!(answer.status, AnswerStatus::Done);
    let (stored, _) = world.store.jobs().unwrap();
    assert_eq!(stored[0].turns[0].answers[0].steps[0].output, "a.rs");
}

#[gpui_kit::test]
fn a_stopped_agent_hears_that_the_user_did_it(cx: &mut TestAppContext) {
    const HEARS: &str = r#"case $PWD in */takip) exit;; esac
dir=$(dirname "$0"); cat >> "$dir/duydu"
[ -e "$dir/ilk" ] && again=1; touch "$dir/ilk"
echo '{"type":"thread.started","thread_id":"t1"}'
[ "$again" ] || exec sleep 30
echo '{"type":"turn.completed"}'"#;
    let (world, workspace, cx) = open(cx, HEARS, &[Provider::Chatgpt]);
    let id = workspace.update(cx, |w, cx| {
        assert!(w.send("ilk".into(), vec![Provider::Chatgpt], cx));
        w.jobs()[0].id.clone()
    });
    let known = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| !w.jobs()[0].sessions.is_empty())
    };
    for _ in 0..500 {
        if known(cx) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(known(cx));
    workspace.update(cx, |w, cx| {
        w.stop("Esc", cx);
        assert!(w.reply_in(&id, None, "neden durdun".into(), cx));
    });
    settle(&workspace, cx);
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.jobs()[0].turns[0].answers[0].status, AnswerStatus::Done);
        assert!(w.jobs()[0].sessions.contains_key(&Provider::Chatgpt));
    });
    let heard = fs::read_to_string(world.store.root().join("duydu")).unwrap();
    let after = heard.split_once(masa::texts::to_model::USER_STOPPED);
    assert!(after.unwrap().1.contains("neden durdun"));
}

#[gpui_kit::test]
fn stopping_sends_what_was_waiting(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, HANGS, &[Provider::Chatgpt]);
    workspace.update(cx, |w, cx| {
        assert!(w.send("ilk".into(), vec![Provider::Chatgpt], cx));
        assert!(w.send("dur, şunu yap".into(), vec![Provider::Chatgpt], cx));
        w.stop("Esc", cx);
        let job = &w.jobs()[0];
        assert_eq!(job.turns.len(), 1);
        assert_eq!(job.turns[0].answers[0].steps[0].what, "dur, şunu yap");
        assert!(job.is_running());
        w.stop("Esc", cx);
    });
}

#[gpui_kit::test]
fn how_to_speak_is_told_with_every_message(cx: &mut TestAppContext) {
    let script = format!(
        r#"case $PWD in */takip) exit;; esac
printf '%s\n' "$*" > "$(dirname "$0")/sistem"
cat > "$(dirname "$0")/soru" < /dev/stdin
{ANSWERS}"#
    );
    let (world, workspace, cx) = open(cx, &script, &[Provider::Chatgpt]);
    let root = world.store.root().to_path_buf();
    fs::write(root.join("konusma.md"), "iki cümleyi geçme\n").unwrap();
    fs::write(root.join("kurallar.md"), "sormadan gönderme\n").unwrap();
    workspace.update(cx, |w, cx| {
        assert!(w.send("selam".into(), vec![Provider::Chatgpt], cx));
    });
    settle(&workspace, cx);
    for file in ["sistem", "soru"] {
        let told = fs::read_to_string(root.join(file)).unwrap();
        assert!(told.contains("iki cümleyi geçme"), "{file}: {told}");
    }
    let system = fs::read_to_string(root.join("sistem")).unwrap();
    assert!(system.contains("sormadan gönderme"), "{system}");
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.jobs()[0].turns[0].prompt, "selam", "sohbette görünmez");
    });
}

#[gpui_kit::test]
fn a_long_waiting_message_leaves_room_for_the_rest(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, HANGS, &[Provider::Chatgpt]);
    workspace.update(cx, |w, cx| {
        assert!(w.send("ilk".into(), vec![Provider::Chatgpt], cx));
        for _ in 0..4 {
            assert!(w.send("uzun bir söz ".repeat(400), vec![Provider::Chatgpt], cx));
        }
        cx.notify();
    });
    cx.run_until_parked();
    let waiting = cx.debug_bounds("waiting").unwrap();
    assert!(waiting.size.height <= px(240.), "{waiting:?}");
    workspace.update(cx, |w, cx| w.stop("Esc", cx));
}

#[gpui_kit::test]
fn another_agent_takes_over_only_when_picked_in_this_job(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, HANGS, &[Provider::Chatgpt, Provider::Gemini]);
    let gemini = vec![Provider::Gemini];
    workspace.update(cx, |w, cx| {
        assert!(w.send("ilk".into(), vec![Provider::Chatgpt], cx));
        assert!(w.send("bunu da yap".into(), gemini.clone(), cx));
        assert_eq!(
            w.jobs()[0].turns.len(),
            1,
            "burada seçilmeyen ajan kimseyi durdurmaz"
        );
        assert_eq!(w.jobs()[0].queue, ["bunu da yap"]);

        w.toggle_target(Provider::Claude, cx);
        assert!(!w.send("claude devam et".into(), vec![Provider::Claude], cx));
        assert!(
            w.jobs()[0].is_running(),
            "kurulu olmayan ajan için kimse durmaz"
        );

        w.toggle_target(Provider::Gemini, cx);
        assert!(w.send("gemini sen devam et".into(), gemini.clone(), cx));
        let job = &w.jobs()[0];
        assert_eq!(job.turns[0].answers[0].status, AnswerStatus::Stopped);
        assert_eq!(job.turns[1].prompt, "bunu da yap\n\ngemini sen devam et");
        assert_eq!(job.turns[1].answers[0].provider, Provider::Gemini);
        assert!(job.queue.is_empty());

        assert!(w.send("bir de bu".into(), gemini, cx));
        assert_eq!(w.jobs()[0].turns.len(), 2, "çalışana yazmak devretmez");
        w.stop("Esc", cx);
        w.stop("Esc", cx);
    });
}

const EXPLAINS: &str = r#"cat > /dev/null
echo '{"type":"thread.started","thread_id":"t1"}'
echo '{"type":"item.completed","item":{"type":"agent_message","text":"bak\\n```cizim\\n{\"tur\":\"akis\",\"parcalar\":[{\"id\":\"a\"},{\"id\":\"b\"}],\"oklar\":[[\"a\",\"b\"]],\"adimlar\":[{\"anlat\":\"bir\"},{\"anlat\":\"iki\"},{\"anlat\":\"son\"}]}\\n```\\nsonra"}}'
echo '{"type":"item.completed","item":{"type":"agent_message","text":"```cizim\\n{\"tur\":\"grafik\",\"degerler\":[[\"x\",3]]}\\n```"}}'
echo '{"type":"turn.completed"}'"#;

#[gpui_kit::test]
fn a_figure_plays_once_and_then_follows_the_keys(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, EXPLAINS, &[Provider::Chatgpt]);
    cx.update(|_, cx| ui::bind_keys(cx));
    workspace.update(cx, |w, cx| {
        assert!(w.send("anlat".into(), vec![Provider::Chatgpt], cx));
    });
    settle(&workspace, cx);
    let shown = |cx: &mut VisualTestContext| workspace.read_with(cx, |w, cx| w.shown_picture(cx));
    let staged = |cx: &mut VisualTestContext| workspace.read_with(cx, |w, cx| w.staged_picture(cx));
    assert_eq!(shown(cx), Some(0));
    let mut seen = vec![0];
    for _ in 0..40 {
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
        seen.extend(shown(cx));
    }
    seen.dedup();
    assert_eq!(seen, [0, 1, 2], "bir kez baştan sona oynamalı");
    cx.simulate_keystrokes("cmd-d");
    assert_eq!(staged(cx), Some(2));
    cx.simulate_keystrokes("left");
    assert_eq!(staged(cx), Some(1));
    cx.simulate_keystrokes("right right");
    assert_eq!(staged(cx), Some(0));
    cx.simulate_keystrokes("left escape");
    assert_eq!((shown(cx), staged(cx)), (Some(2), None));
    cx.simulate_keystrokes("left");
    assert_eq!(shown(cx), Some(1));
    cx.simulate_input("evam");
    cx.simulate_keystrokes("left left left left");
    cx.simulate_input("d");
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.shown_picture(cx), Some(1));
        assert_eq!(w.staged_picture(cx), None);
        assert_eq!(w.composer().read(cx).value(), "devam");
    });
}

#[gpui_kit::test]
fn clicking_a_notification_opens_its_job(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    let id = cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.listen_for_clicks(window, cx);
            assert!(w.send("bir iş".into(), vec![Provider::Chatgpt], cx));
            let id = w.jobs()[0].id.clone();
            w.select(None, window, cx);
            id
        })
    });
    settle(&workspace, cx);
    let click = |tag: &str, cx: &mut VisualTestContext| {
        cx.simulate_system_notification_response(SystemNotificationResponse {
            tag: tag.to_string().into(),
            action_id: None,
        });
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| w.selected().map(String::from))
    };
    assert_eq!(click(&id, cx), Some(id.clone()));
    assert_eq!(click("maskot", cx), None);
}

#[gpui_kit::test]
fn escape_closes_the_search_first_and_then_stops(cx: &mut TestAppContext) {
    cx.update(ui::bind_keys);
    let (_world, workspace, cx) = open(cx, HANGS, &[Provider::Chatgpt]);
    workspace.update(cx, |w, cx| {
        assert!(w.send("dur".into(), vec![Provider::Chatgpt], cx));
    });
    cx.run_until_parked();
    let status = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, _| w.jobs()[0].turns[0].answers[0].status)
    };
    cx.simulate_keystrokes("cmd-,");
    assert!(workspace.read_with(cx, |w, _| w.settings_are_open()));
    cx.simulate_keystrokes("escape");
    assert!(!workspace.read_with(cx, |w, _| w.settings_are_open()));
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("escape");
    assert_eq!(
        status(cx),
        AnswerStatus::Running,
        "basılı kalan tuş durdurmamalı"
    );
    std::thread::sleep(std::time::Duration::from_millis(650));
    cx.simulate_input("yarım kalan yazı");
    cx.simulate_keystrokes("escape");
    assert_eq!(status(cx), AnswerStatus::Stopped);
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.composer().read(cx).value(), "yarım kalan yazı");
    });
}

#[gpui_kit::test]
fn only_a_double_press_of_command_shows_the_shortcuts(cx: &mut TestAppContext) {
    cx.update(ui::bind_keys);
    let (_world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    let press = |cx: &mut VisualTestContext| {
        cx.simulate_modifiers_change(Modifiers::command());
        cx.simulate_modifiers_change(Modifiers::none());
    };
    let shown = |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.shows_keys());

    cx.simulate_modifiers_change(Modifiers::command());
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert!(!shown(cx), "basılı tutmak açmamalı");
    cx.simulate_keystrokes("cmd-b");
    cx.simulate_modifiers_change(Modifiers::none());
    press(cx);
    assert!(!shown(cx), "araya tuş girince sayılmamalı");
    press(cx);
    assert!(shown(cx));
    std::thread::sleep(Duration::from_millis(450));
    press(cx);
    assert!(shown(cx), "tek basış kapatmamalı");
    press(cx);
    assert!(!shown(cx));
}

#[gpui_kit::test]
fn keys_step_through_the_jobs_unless_typing(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    cx.update(|_, cx| ui::bind_keys(cx));
    for prompt in ["ilk", "ikinci"] {
        cx.update(|window, cx| {
            workspace.update(cx, |w, cx| {
                w.select(None, window, cx);
                assert!(w.send(prompt.into(), vec![Provider::Chatgpt], cx));
            })
        });
        settle(&workspace, cx);
    }
    let selected =
        |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.selected().map(String::from));
    let newest = selected(cx);
    for (back, forward) in [("cmd-ğ", "cmd-ü"), ("cmd-shift-left", "cmd-shift-right")] {
        cx.simulate_keystrokes(back);
        let older = selected(cx);
        assert!(older.is_some() && older != newest);
        cx.simulate_keystrokes(forward);
        assert_eq!(selected(cx), newest);
    }
    cx.simulate_input("silinecek");
    cx.simulate_keystrokes("cmd-shift-left");
    cx.simulate_input("yeni");
    assert_eq!(selected(cx), newest);
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.composer().read(cx).value(), "yeni")
    });
}

#[gpui_kit::test]
fn command_arrows_step_through_the_questions_unless_typing(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    // Same binding order as in the app.
    cx.update(|_, cx| ui::bind_keys(cx));
    for prompt in ["ilk", "ikinci"] {
        workspace.update(cx, |w, cx| {
            assert!(w.send(prompt.into(), vec![Provider::Chatgpt], cx));
        });
        settle(&workspace, cx);
    }
    let turn = |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.viewed_turn());
    assert_eq!(turn(cx), Some(1));
    cx.simulate_keystrokes("cmd-left");
    assert_eq!(turn(cx), Some(0));
    cx.simulate_keystrokes("cmd-right");
    assert_eq!(turn(cx), Some(1));
    cx.simulate_input("bc");
    cx.simulate_keystrokes("cmd-left");
    cx.simulate_input("a");
    assert_eq!(turn(cx), Some(1));
    workspace.read_with(cx, |w, cx| assert_eq!(w.composer().read(cx).value(), "abc"));
}

fn two_projects(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    for folder in ["/yok/is/api", "/yok/is/web"] {
        workspace.update(cx, |w, cx| w.set_folder(folder.into(), cx));
        cx.simulate_input("fikir");
        workspace.update_in(cx, |w, window, cx| w.defer_message(window, cx));
    }
}

fn place(workspace: &Entity<Workspace>, job: usize, cx: &mut VisualTestContext) -> [String; 2] {
    workspace.read_with(cx, |w, _| {
        let (a, p) = w.shelf().places().of(&w.jobs()[job]).unwrap();
        let area = &w.shelf().areas[a];
        [area.name.clone(), area.projects[p].name.clone()]
    })
}

#[gpui_kit::test]
fn the_list_is_walked_with_the_keyboard(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ANSWERS, &[]);
    cx.update(|_, cx| ui::bind_keys(cx));
    two_projects(&workspace, cx);
    assert_eq!(place(&workspace, 0, cx), ["İş", "web"]);
    cx.simulate_keystrokes("cmd-l down right down cmd-x tab");
    cx.simulate_keystrokes("cmd-shift-n");
    cx.simulate_input("Benim işim");
    cx.simulate_keystrokes("enter cmd-v");
    assert_eq!(place(&workspace, 0, cx), ["Kişisel", "Benim işim"]);
    assert_eq!(place(&workspace, 1, cx), ["İş", "api"]);
    let saved = world.store.shelf().unwrap();
    workspace.read_with(cx, |w, _| assert_eq!(*w.shelf(), saved));
    cx.simulate_keystrokes("enter");
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.selected(), Some(w.jobs()[0].id.as_str()));
    });
    workspace.update_in(cx, |w, window, cx| w.select(None, window, cx));
    cx.simulate_keystrokes("cmd-l escape");
    cx.simulate_input("yazı");
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.composer().read(cx).value().trim(), "yazı");
    });
}

#[gpui_kit::test]
fn an_unnamed_project_disappears_and_a_full_one_stays(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[]);
    cx.update(|_, cx| ui::bind_keys(cx));
    two_projects(&workspace, cx);
    let count = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, _| w.shelf().current().projects.len())
    };
    cx.simulate_keystrokes("cmd-shift-n");
    assert_eq!(count(cx), 3);
    cx.simulate_keystrokes("escape");
    assert_eq!(count(cx), 2);
    cx.simulate_keystrokes("cmd-shift-backspace");
    assert_eq!(count(cx), 2);
    workspace.read_with(cx, |w, _| assert!(w.notice().is_some()));
}

#[gpui_kit::test]
fn the_mouse_drags_jobs_projects_and_onto_areas(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[]);
    cx.update(|_, cx| ui::bind_keys(cx));
    two_projects(&workspace, cx);
    out(&workspace, false, cx);
    let drag = |cx: &mut VisualTestContext, from: &str, to: &str| {
        redraw(&workspace, cx);
        let (from, to) = (middle(from, cx).unwrap(), middle(to, cx).unwrap());
        cx.simulate_mouse_move(from, None, Modifiers::none());
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
        for step in 1..=20 {
            let at = from + (to - from) * (step as f32 / 20.);
            cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
            cx.executor().advance_clock(Duration::from_millis(250));
            cx.run_until_parked();
        }
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        redraw(&workspace, cx);
    };
    press(&workspace, "group-Left-web", cx);
    drag(cx, "row-Left-fikir", "group-Left-api");
    assert_eq!(place(&workspace, 0, cx), ["İş", "api"]);
    drag(cx, "group-Left-api", "area-1");
    assert_eq!(place(&workspace, 0, cx), ["Kişisel", "api"]);
}

#[gpui_kit::test]
fn a_right_click_throws_a_job_away(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[]);
    cx.update(|_, cx| ui::bind_keys(cx));
    two_projects(&workspace, cx);
    let row = |x: f32, n: usize| point(px(x), px(166. + 32. * n as f32));
    let glide = |cx: &mut VisualTestContext, to: Point<Pixels>| {
        for _ in 0..3 {
            cx.simulate_mouse_move(to, None, Modifiers::none());
            cx.executor().advance_clock(Duration::from_millis(250));
            cx.run_until_parked();
        }
    };
    let right_click = |cx: &mut VisualTestContext, at: Point<Pixels>| {
        glide(cx, at);
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
    };
    let thrown = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, _| {
            let jobs = w.jobs().iter();
            jobs.filter(|j| j.trashed_at.is_some()).count()
        })
    };
    out(&workspace, false, cx);
    press(&workspace, "group-Left-api", cx);
    right_click(cx, row(100., 1));
    cx.simulate_keystrokes("escape");
    for _ in 0..2 {
        cx.simulate_click(row(130., 1) + point(px(0.), px(20.)), Modifiers::none());
    }
    assert_eq!(thrown(cx), 0, "Esc menüyü kapatır");
    press(&workspace, "group-Left-api", cx);
    right_click(cx, row(240., 1));
    let item = row(240., 1) + point(px(50.), px(20.));
    glide(cx, item);
    cx.simulate_click(item, Modifiers::none());
    assert_eq!(thrown(cx), 1);
    glide(cx, row(20., 0));
    right_click(cx, row(100., 0));
    cx.simulate_click(row(130., 0) + point(px(0.), px(70.)), Modifiers::none());
    let projects = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, _| w.shelf().current().projects.len())
    };
    assert_eq!(projects(cx), 1);
}

#[gpui_kit::test]
fn a_new_job_starts_inside_the_chosen_project(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    cx.update(|_, cx| ui::bind_keys(cx));
    let folder = world._dir.path().join("deneyler");
    fs::create_dir(&folder).unwrap();
    workspace.update(cx, |w, cx| {
        w.toggle_target(Provider::Claude, cx);
        w.toggle_target(Provider::Chatgpt, cx);
        w.set_folder(folder.clone(), cx);
    });
    cx.simulate_input("ilk");
    cx.simulate_keystrokes("cmd-k");
    workspace.update(cx, |w, cx| w.set_folder("/yok/is/web".into(), cx));
    cx.simulate_input("ikinci");
    cx.simulate_keystrokes("cmd-k cmd-l cmd-n");
    cx.simulate_input("selam");
    cx.simulate_keystrokes("enter");
    settle(&workspace, cx);
    assert_eq!(place(&workspace, 0, cx)[1], "deneyler");
    workspace.read_with(cx, |w, _| assert_eq!(w.jobs()[0].folder, Some(folder)));

    cx.simulate_keystrokes("cmd-shift-n");
    cx.simulate_input("Klasörü yok");
    cx.simulate_keystrokes("enter cmd-n");
    cx.simulate_input("selam");
    cx.simulate_keystrokes("enter");
    settle(&workspace, cx);
    assert_eq!(place(&workspace, 0, cx)[1], "Klasörü yok");

    let id = workspace.read_with(cx, |w, _| {
        let projects = &w.shelf().current().projects;
        let here = projects.iter().find(|p| p.name == "deneyler").unwrap();
        here.id.clone()
    });
    let name: &'static str = format!("new-in-{id}").leak();
    for x in [20., 20., 20., 100.] {
        cx.simulate_mouse_move(point(px(x), px(166.)), None, Modifiers::none());
        cx.executor().advance_clock(Duration::from_millis(250));
        cx.run_until_parked();
    }
    let plus = cx.debug_bounds(name).unwrap().center();
    cx.simulate_click(plus, Modifiers::none());
    workspace.read_with(cx, |w, _| assert_eq!(w.selected(), None));
    cx.simulate_input("artıyla");
    cx.simulate_keystrokes("enter");
    settle(&workspace, cx);
    assert_eq!(place(&workspace, 0, cx)[1], "deneyler");
}

#[gpui_kit::test]
fn names_and_pins_decide_what_comes_first(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ANSWERS, &[]);
    cx.update(|_, cx| ui::bind_keys(cx));
    for (folder, thought) in [("web", "ceviz"), ("api", "elma"), ("web", "armut")] {
        let folder = Path::new("/yok/is").join(folder);
        workspace.update(cx, |w, cx| w.set_folder(folder, cx));
        cx.simulate_input(thought);
        cx.simulate_keystrokes("cmd-k");
    }
    let reached = |keys: &str, cx: &mut VisualTestContext| {
        cx.simulate_keystrokes(keys);
        cx.simulate_keystrokes("enter");
        let title = workspace.read_with(cx, |w, _| {
            let id = w.selected().unwrap().to_string();
            w.jobs().iter().find(|j| j.id == id).unwrap().title.clone()
        });
        workspace.update_in(cx, |w, window, cx| w.select(None, window, cx));
        title
    };
    assert_eq!(reached("cmd-l right down", cx), "elma");
    assert_eq!(reached("cmd-l down right down", cx), "armut");
    assert_eq!(reached("cmd-l down right down down", cx), "ceviz");
    cx.simulate_keystrokes("cmd-l down right down down cmd-p escape");
    assert_eq!(reached("cmd-l", cx), "ceviz");
    let saved = world.store.shelf().unwrap();
    workspace.read_with(cx, |w, _| assert_eq!(*w.shelf(), saved));
    cx.simulate_keystrokes("cmd-l cmd-p escape");
    cx.simulate_keystrokes("cmd-l down cmd-p escape");
    assert_eq!(
        reached("cmd-l right down", cx),
        "armut",
        "sabitlenen proje üstte"
    );
    cx.simulate_keystrokes("cmd-l right down alt-down enter");
    assert_eq!(place(&workspace, 0, cx)[1], "api");
}

#[gpui_kit::test]
fn writing_to_a_job_in_the_trash_takes_it_back(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    workspace.update(cx, |w, cx| {
        assert!(w.send("bir".into(), vec![Provider::Chatgpt], cx))
    });
    settle(&workspace, cx);
    let id = workspace.read_with(cx, |w, _| w.jobs()[0].id.clone());
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.trash(&id, window, cx);
            w.select(Some(id.clone()), window, cx);
            assert!(w.jobs()[0].trashed_at.is_some());
            assert!(w.send("iki".into(), vec![Provider::Chatgpt], cx));
        })
    });
    settle(&workspace, cx);
    let job = world.store.jobs().unwrap().0.remove(0);
    assert_eq!((job.turns.len(), job.trashed_at), (2, None));
}

#[gpui_kit::test]
fn a_job_gets_a_title_that_says_what_it_is_about(cx: &mut TestAppContext) {
    let title = r#"{"type":"item.completed","item":{"id":"1","type":"agent_message","text":"{\"baslik\":\"Kahve menüsü sayfası\"}"}}"#;
    let script = format!(
        "case $PWD in */takip) cat > /dev/null; echo '{title}'; echo '{{\"type\":\"turn.completed\"}}'; exit;; esac\n{ANSWERS}"
    );
    let (world, workspace, cx) = open(cx, &script, &[Provider::Chatgpt]);
    workspace.update(cx, |w, cx| {
        assert!(w.send("şuna bir bakar mısın".into(), vec![Provider::Chatgpt], cx));
        assert_eq!(w.jobs()[0].title, "şuna bir bakar mısın");
    });
    settle(&workspace, cx);
    for _ in 0..300 {
        cx.run_until_parked();
        if workspace.read_with(cx, |w, _| w.jobs()[0].named) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let job = world.store.jobs().unwrap().0.remove(0);
    assert_eq!(
        (job.title.as_str(), job.named),
        ("Kahve menüsü sayfası", true)
    );
}

#[gpui_kit::test]
fn a_note_that_was_used_can_be_read(cx: &mut TestAppContext) {
    let side = tempfile::tempdir().unwrap();
    let script = r##"print('{"records":[{"source":"a/Bos.md","text":"# Bos"},{"source":"a/Dolu.md","text":"# Dolu\\nsu iç"}]}')"##;
    fs::write(side.path().join("beyin.py"), script).unwrap();
    let (_world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    workspace.update(cx, |w, cx| {
        w.settings.vault = Some(side.path().into());
        assert!(w.send("bir".into(), vec![Provider::Chatgpt], cx));
    });
    settle(&workspace, cx);
    workspace.read_with(cx, |w, _| {
        let notes = &w.jobs()[0].turns[0].notes;
        assert_eq!(notes.len(), 1, "boş not eklenmez");
    });
    assert!(cx.debug_bounds("note-text").is_none());
    // The open rail covers the rest of the name.
    let name = cx.debug_bounds("note-used-0").unwrap();
    let end = point(name.right() - px(3.), name.center().y);
    cx.simulate_click(end, Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("note-text").is_some());
}

#[gpui_kit::test]
fn an_answer_that_went_on_before_the_notes_came_starts_once(cx: &mut TestAppContext) {
    let side = tempfile::tempdir().unwrap();
    let started = side.path().join("baslayan");
    let came = side.path().join("notlar");
    let script = format!(
        "case $PWD in */takip) exit;; esac\necho x >> '{}'\nexec sleep 30",
        started.display()
    );
    let notes = format!(
        "import time\ntime.sleep(1)\nopen({:?}, 'w').close()\nprint('{{\"records\":[]}}')\n",
        came.display().to_string()
    );
    fs::write(side.path().join("beyin.py"), notes).unwrap();
    let (_world, workspace, cx) = open(cx, &script, &[Provider::Chatgpt]);
    workspace.update(cx, |w, cx| {
        w.settings.vault = Some(side.path().into());
        assert!(w.send("bir".into(), vec![Provider::Chatgpt], cx));
        assert!(w.send("iki".into(), vec![Provider::Chatgpt], cx));
        w.stop("Esc", cx);
    });
    let mut after = 0;
    for _ in 0..1000 {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
        after += usize::from(came.exists());
        if after > 100 {
            break;
        }
    }
    assert!(after > 100, "notlar gelmedi");
    assert_eq!(fs::read_to_string(&started).unwrap().lines().count(), 1);
    workspace.update(cx, |w, cx| w.stop("Esc", cx));
}

#[gpui_kit::test]
fn a_watch_outlives_a_job_file_that_cannot_be_read(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    let root = world.store.root();
    fs::write(root.join("jobs/bozuk.json"), "{").unwrap();
    for job in ["bozuk", "yok"] {
        let watch = Watch {
            id: job.into(),
            job: job.into(),
            agent: Provider::Chatgpt,
            reason: "bak".into(),
            folder: root.into(),
            command: None,
            every: Some(600),
            at: None,
            repeat: true,
            due: u64::MAX,
            limit: false,
            started: false,
            found: None,
        };
        watch.add(root).unwrap();
    }
    workspace.update(cx, |w, cx| w.watch(cx));
    let left: Vec<_> = watch::all(root).into_iter().map(|w| w.job).collect();
    assert_eq!(left, ["bozuk"]);
}

#[gpui_kit::test]
fn the_question_and_the_answer_are_selected_together(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    cx.update(|_, cx| ui::bind_keys(cx));
    workspace.update(cx, |w, cx| {
        assert!(w.send("selam sana".into(), vec![Provider::Chatgpt], cx));
    });
    settle(&workspace, cx);
    let frame = |cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    };
    frame(cx);
    frame(cx);
    let size = cx.update(|window, _| window.viewport_size());
    let (from, to) = (
        point(px(76.), px(30.)),
        point(size.width - px(4.), size.height * 0.6),
    );
    cx.simulate_mouse_move(from, None, Modifiers::none());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    for step in 1..=20 {
        let at = from + (to - from) * (step as f32 / 20.);
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
        frame(cx);
    }
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    frame(cx);
    cx.simulate_keystrokes("cmd-c");
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    let copied = copied.unwrap_or_default();
    let (question, answer) = (copied.find("selam sana"), copied.find("merhaba"));
    assert!(question.is_some() && question < answer, "{copied:?}");
}

#[gpui_kit::test]
fn an_agent_goes_on_when_its_limit_starts_over(cx: &mut TestAppContext) {
    const FULL: &str = r#"read -r line
echo '{"type":"system","subtype":"init","session_id":"s1"}'
echo '{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":4102444800}}'
echo '{"type":"result","subtype":"success","is_error":true,"result":"limit"}'"#;
    const GOES_ON: &str = r#"read -r line; echo "$* $line" > duydu
echo "${line%?},\"isReplay\":true}"
echo '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"text":"bitti"}},"parent_tool_use_id":null}'
echo '{"type":"result","subtype":"success"}'"#;
    let (world, workspace, cx) = open(cx, FULL, &[Provider::Claude]);
    let root = world.store.root().to_path_buf();
    let folder = root.clone();
    workspace.update(cx, |w, cx| {
        w.set_folder(folder, cx);
        assert!(w.send("uzun iş".into(), vec![Provider::Claude], cx));
    });
    settle(&workspace, cx);
    let mut rest = watch::all(&root).remove(0);
    assert!(rest.limit && rest.due > 4_102_444_800_000);
    workspace.read_with(cx, |w, _| assert_eq!(w.jobs()[0].waiting(), None));

    program(&root, GOES_ON);
    rest.due = 0;
    rest.update(&root).unwrap();
    for _ in 0..40 {
        workspace.update(cx, |w, cx| w.watch(cx));
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
    }
    settle(&workspace, cx);
    workspace.read_with(cx, |w, _| {
        let turns = &w.jobs()[0].turns;
        let answer = &turns[0].answers[0];
        assert_eq!((turns.len(), answer.status), (1, AnswerStatus::Done));
        assert_eq!(answer.text, "bitti");
        assert_eq!(answer.steps[0].what, "Limit yenilendi, devam ediyor");
    });
    let heard = fs::read_to_string(root.join("duydu")).unwrap();
    assert!(heard.contains("--resume s1") && heard.contains("yarıda kalmıştın"));
    assert!(watch::all(&root).is_empty());

    program(&root, FULL);
    let ask = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.update(cx, |w, cx| {
            assert!(w.send("bir daha".into(), vec![Provider::Claude], cx));
        });
        settle(workspace, cx);
    };
    ask(&workspace, cx);
    assert_eq!(watch::all(&root).len(), 1);
    program(&root, GOES_ON);
    ask(&workspace, cx);
    assert!(watch::all(&root).is_empty(), "kullanıcı kendisi sürdürdü");
}

#[gpui_kit::test]
fn a_name_that_does_not_fit_shows_whole_under_the_pointer(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[]);
    cx.update(|_, cx| ui::bind_keys(cx));
    two_projects(&workspace, cx);
    let shown = |cx: &mut VisualTestContext| {
        let rest = |cx: &mut VisualTestContext, at: Point<Pixels>| {
            for _ in 0..4 {
                cx.simulate_mouse_move(at, None, Modifiers::none());
                cx.executor().advance_clock(Duration::from_millis(250));
                cx.run_until_parked();
            }
            cx.debug_bounds("whole-name").is_some()
        };
        rest(cx, point(px(20.), px(166.)));
        let rows = (0..6).map(|n| point(px(100.), px(166. + 32. * n as f32)));
        rows.filter(|at| rest(cx, *at)).count()
    };
    assert_eq!(shown(cx), 0, "sığan isim kutu açmaz");
    cx.simulate_input("Menü sayfasının önbelleğini sunucuya taşı ve fiyatları temizle");
    workspace.update_in(cx, |w, window, cx| w.defer_message(window, cx));
    out(&workspace, false, cx);
    press(&workspace, "group-Left-web", cx);
    assert_eq!(shown(cx), 1, "yalnız sığmayan ismin tamamı görünür");
}

#[gpui_kit::test]
fn the_second_agent_and_its_task_are_one_click_each(cx: &mut TestAppContext) {
    let all = [Provider::Claude, Provider::Chatgpt, Provider::Gemini];
    let (_world, workspace, cx) = open(cx, "exec sleep 30", &all);
    workspace.update(cx, |w, cx| {
        w.settings.picks.targets = vec![Provider::Claude];
        w.open_menu(Menu::Engine, cx);
        w.open_engine_page(ui::EnginePage::Others, cx);
    });
    cx.run_until_parked();
    std::thread::sleep(Duration::from_millis(400));
    let mut click = |name: &'static str| {
        workspace.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let place = cx.debug_bounds(name).unwrap();
        let top = point(place.center().x, place.top() + px(6.));
        cx.simulate_click(top, Modifiers::none());
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| (w.picks().targets.len(), w.picks().way()))
    };
    assert_eq!(click("second-Gemini"), (2, Way::Checked));
    assert_eq!(click("way-Apart"), (2, Way::Apart));
    assert_eq!(click("second-ChatGPT"), (3, Way::Apart));
    assert_eq!(click("way-Alone"), (1, Way::Alone));
    assert_eq!(click("way-Checked"), (2, Way::Checked));
}

#[gpui_kit::test]
fn the_summary_shows_one_list_and_stays_on_it(cx: &mut TestAppContext) {
    use ui::desk::Group;
    let (_world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    let shown = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| w.shown_group())
    };
    assert_eq!(shown(cx), None);
    let run = |cx: &mut VisualTestContext, text: &str| {
        workspace.update_in(cx, |w, window, cx| {
            assert!(w.send(text.into(), vec![Provider::Chatgpt], cx));
            w.select(None, window, cx);
        });
        settle(&workspace, cx);
    };
    run(cx, "bir");
    assert_eq!(shown(cx), Some(Group::Waiting), "okunmamış öne gelir");
    let id = workspace.read_with(cx, |w, _| w.jobs()[0].id.clone());
    workspace.update_in(cx, |w, window, cx| {
        w.select(Some(id), window, cx);
        w.select(None, window, cx);
    });
    assert_eq!(shown(cx), Some(Group::Recent));
    workspace.update_in(cx, |w, window, cx| {
        assert!(w.send("iki".into(), vec![Provider::Chatgpt], cx));
        w.select(None, window, cx);
    });
    cx.run_until_parked();
    let tab = cx.debug_bounds("group-Recent").unwrap().center();
    cx.simulate_click(tab, Modifiers::none());
    settle(&workspace, cx);
    assert!(cx.debug_bounds("group-Waiting").is_some());
    assert_eq!(
        shown(cx),
        Some(Group::Recent),
        "liste kendiliğinden değişmez"
    );
}

#[gpui_kit::test]
fn questions_asked_together_are_answered_together(cx: &mut TestAppContext) {
    let script = r#"cat > /dev/null
echo '{"type":"thread.started","thread_id":"t1"}'
echo '{"type":"item.completed","item":{"type":"agent_message","text":"Hangi dil?\\n- [1] (Recommended) C\\n- [2] Rust\\n\\nKurayım mı?\\n- [1] Evet\\n- [2] Hayır\\n"}}'
echo '{"type":"turn.completed"}'"#;
    let (_world, workspace, cx) = open(cx, script, &[Provider::Chatgpt]);
    workspace.update(cx, |w, cx| {
        assert!(w.send("başla".into(), vec![Provider::Chatgpt], cx))
    });
    settle(&workspace, cx);
    let click = |cx: &mut VisualTestContext, name| {
        cx.run_until_parked();
        let place = cx.debug_bounds(name).unwrap();
        cx.simulate_click(place.center(), Modifiers::none());
        cx.run_until_parked();
    };
    let said = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |w, _| {
            let steps = w.jobs()[0].turns[0].answers[0].steps.iter();
            steps.map(|step| step.what.clone()).collect::<Vec<_>>()
        })
    };
    click(cx, "pick-0-0-1");
    click(cx, "send-picks");
    assert!(said(cx).is_empty(), "cevapsız soru varken gönderilmez");
    click(cx, "pick-0-1-0");
    click(cx, "send-picks");
    assert_eq!(said(cx), ["Hangi dil? Rust\nKurayım mı? Evet"]);
    settle(&workspace, cx);
    workspace.read_with(cx, |w, _| {
        let asked = w.jobs()[0].turns[0].answers[0].asked();
        assert_eq!(asked.len(), 2, "yalnız yeni sorular sayılır");
    });
    click(cx, "pick-0-0-0");
    click(cx, "pick-0-1-1");
    click(cx, "send-picks");
    assert_eq!(said(cx)[1], "Hangi dil? C (Önerilen)\nKurayım mı? Hayır");
    settle(&workspace, cx);
}

#[gpui_kit::test]
fn each_area_has_its_own_folder_for_new_jobs(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    let folder = |name: &str| {
        let folder = world._dir.path().join(name);
        fs::create_dir(&folder).unwrap();
        folder
    };
    let (work, own, other) = (folder("is"), folder("kisisel"), folder("baska"));
    let start = |cx: &mut VisualTestContext, name: &str| {
        cx.update(|window, cx| workspace.update(cx, |w, cx| w.select(None, window, cx)));
        workspace.update(cx, |w, cx| {
            assert!(w.send(name.into(), vec![Provider::Chatgpt], cx));
        });
        settle(&workspace, cx);
        workspace.read_with(cx, |w, _| w.jobs()[0].folder.clone())
    };
    start(cx, "ilk");
    let areas = world.store.shelf().unwrap().areas;
    workspace.update(cx, |w, cx| {
        w.set_area_folder(&areas[0].id, Some(work.clone()), cx);
        w.set_area_folder(&areas[1].id, Some(own.clone()), cx);
    });
    assert_eq!(start(cx, "iş"), Some(work.clone()));
    assert_eq!(start(cx, "öbür iş"), Some(work.clone()));
    workspace.update(cx, |w, cx| w.set_folder(other.clone(), cx));
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.jobs()[0].folder, Some(other.clone()));
        assert_eq!(w.jobs()[1].folder, Some(work.clone()));
    });
    assert_eq!(start(cx, "yine iş"), Some(work.clone()));
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.select(None, window, cx);
            w.show_folders_of(1, cx);
        })
    });
    assert_eq!(start(cx, "kişisel"), Some(own.clone()));
    assert_eq!(start(cx, "yine kişisel"), Some(own));
}

const TEAM: &str = r#"said=$(cat)
case "$said" in
*"bir alt ajansın"*|*"Bir swarm"*|*"panodan sana yazıldı"*) ;;
*) sleep 30;;
esac
echo '{"type":"thread.started","thread_id":"t1"}'
echo '{"type":"item.completed","item":{"type":"agent_message","text":"merhaba"}}'
echo '{"type":"turn.completed"}'"#;

fn until(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    done: impl Fn(&Workspace) -> bool,
) {
    for _ in 0..2000 {
        cx.run_until_parked();
        if workspace.read_with(cx, |w, _| done(w)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("beklenen olmadı");
}

#[gpui_kit::test]
fn sub_agents_report_to_the_chat_that_started_them(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, TEAM, &[Provider::Chatgpt]);
    let chief = workspace.update(cx, |w, cx| {
        assert!(w.send("büyük iş".into(), vec![Provider::Chatgpt], cx));
        w.jobs()[0].id.clone()
    });
    let task = |name: &str| approval::Task {
        name: name.into(),
        text: "testleri oku".into(),
        agent: None,
    };
    let send = |count: usize| {
        let errand = approval::Errand {
            job: chief.clone(),
            agent: "ChatGPT".into(),
            reads: false,
            tasks: (0..count).map(|ix| task(&format!("İş {ix}"))).collect(),
        };
        let root = world.store.root().to_path_buf();
        world
            ._runtime
            .spawn(async move { approval::send(&root, &errand).await })
    };
    let many = send(7);
    until(&workspace, cx, |_| many.is_finished());
    assert_eq!(workspace.read_with(cx, |w, _| w.jobs().len()), 1);
    let two = send(2);
    until(&workspace, cx, |_| two.is_finished());
    let told = world._runtime.block_on(two).unwrap().unwrap();
    assert!(told.contains("<alt_ajan ad=\"İş 0\">\nmerhaba"), "{told}");
    assert!(told.contains("İş 1"), "{told}");
    workspace.read_with(cx, |w, _| {
        assert_eq!(w.jobs().len(), 3);
        assert_eq!(w.recents().len(), 1);
        assert!(w.jobs().iter().any(|j| j.id == chief && j.is_running()));
    });
    let strip = cx.debug_bounds("sub-agents").unwrap();
    assert!(strip.size.height < px(110.));
    let chip = cx.debug_bounds("sub-agent").unwrap().center();
    cx.simulate_click(chip, Modifiers::default());
    workspace.read_with(cx, |w, _| assert_ne!(w.selected(), Some(chief.as_str())));

    workspace.update(cx, |w, _| assert!(w.working_under(&chief).is_empty()));
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.select(Some(chief.clone()), window, cx);
            w.stop("Durdur", cx);
        })
    });
    workspace.read_with(cx, |w, _| assert!(w.jobs().iter().all(|j| !j.is_running())));
}

#[gpui_kit::test]
fn a_swarm_is_started_written_to_and_listed_once(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, TEAM, &[Provider::Chatgpt]);
    let button = cx.debug_bounds("swarm").unwrap().center();
    cx.simulate_click(button, Modifiers::default());
    assert!(cx.debug_bounds("crew").is_some());
    let less = cx.debug_bounds("less-ChatGPT").unwrap().center();
    cx.simulate_click(less, Modifiers::default());
    workspace.read_with(cx, |w, _| assert_eq!(w.crew().unwrap().counts, [0, 2, 0]));
    cx.simulate_click(less, Modifiers::default());
    workspace.read_with(cx, |w, _| assert_eq!(w.crew().unwrap().counts, [0, 2, 0]));
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.composer().update(cx, |c, cx| c.focus(window, cx))
        })
    });
    cx.simulate_input("testleri düzelt");
    cx.simulate_keystrokes("enter");
    let swarm = workspace.read_with(cx, |w, _| {
        assert_eq!(w.jobs().len(), 3);
        assert_eq!(w.recents().len(), 1);
        w.selected().unwrap().to_string()
    });
    settle(&workspace, cx);
    assert!(cx.debug_bounds("swarm-desk").is_some());
    let calls = |w: &Workspace| {
        let steps = w.jobs().iter().flat_map(|j| &j.turns);
        let steps = steps.flat_map(|t| &t.answers).flat_map(|a| &a.steps);
        steps.filter(|s| s.what.contains("Panodan")).count()
    };
    workspace.read_with(cx, |w, _| assert_eq!(calls(w), 0));
    cx.simulate_input("nasıl gidiyor");
    cx.simulate_keystrokes("enter");
    workspace.read_with(cx, |w, cx| {
        assert_eq!(w.board_posts(&swarm)[0].text, "nasıl gidiyor");
        assert_eq!(w.composer().read(cx).value().as_ref(), "");
    });
    settle(&workspace, cx);
    workspace.read_with(cx, |w, _| assert_eq!(calls(w), 2));
    let stored = world.store.jobs().unwrap().0;
    assert_eq!(stored.iter().filter(|j| j.is_listed()).count(), 1);
    // The list on the left still covers the start of the row.
    let agent = cx.debug_bounds("swarm-agent").unwrap().right_center();
    cx.simulate_click(agent - point(px(12.), px(0.)), Modifiers::default());
    workspace.read_with(cx, |w, _| assert_ne!(w.selected(), Some(swarm.as_str())));
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx.debug_bounds(name).unwrap().center();
    cx.simulate_click(at, Modifiers::default());
}

#[gpui_kit::test]
fn each_half_keeps_its_own_area_chat_and_draft(cx: &mut TestAppContext) {
    let (world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    let area = |w: &Workspace| w.shelf().current().name.clone();
    workspace.update(cx, |w, cx| {
        w.toggle_target(Provider::Claude, cx);
        w.toggle_target(Provider::Chatgpt, cx);
    });
    cx.simulate_input("solda kalan");
    click(cx, "split");
    workspace.read_with(cx, |w, cx| {
        assert!(w.is_split() && !w.is_on_the_right());
        assert_eq!(w.composer().read(cx).value().as_ref(), "solda kalan");
    });
    let left = workspace.read_with(cx, |w, _| area(w));
    click(cx, "half-1");
    cx.simulate_input("sağdaki soru");
    cx.simulate_keystrokes("enter");
    settle(&workspace, cx);
    let right = workspace.read_with(cx, |w, cx| {
        assert!(w.is_on_the_right());
        assert_ne!(area(w), left);
        assert_eq!(w.composer().read(cx).value().as_ref(), "");
        assert!(w.jobs().iter().all(|job| !job.unread));
        w.selected().unwrap().to_string()
    });
    click(cx, "half-0");
    workspace.read_with(cx, |w, cx| {
        assert!(!w.is_on_the_right());
        assert_eq!((w.selected(), area(w)), (None, left.clone()));
        assert_eq!(w.shown(), [right.as_str()]);
        assert_eq!(w.composer().read(cx).value().as_ref(), "solda kalan");
    });
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.select(Some(right.clone()), window, cx));
    });
    workspace.read_with(cx, |w, _| assert!(w.is_on_the_right()));
    let halves = world.store.shelf().unwrap().halves.unwrap();
    assert_ne!(halves[0], halves[1]);

    click(cx, "close-half-0");
    workspace.read_with(cx, |w, _| {
        assert!(!w.is_split());
        assert_eq!(w.selected(), Some(right.as_str()));
        let kept = w.jobs().iter().find(|job| job.is_parked()).unwrap();
        assert_eq!(kept.draft, "solda kalan");
    });
    assert!(world.store.shelf().unwrap().halves.is_none());
}

#[gpui_kit::test]
fn a_half_closes_and_changes_its_area(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    cx.update(|_, cx| ui::bind_keys(cx));
    cx.simulate_keystrokes("cmd-e");
    cx.simulate_keystrokes("ctrl-tab");
    workspace.read_with(cx, |w, _| assert!(w.is_on_the_right()));
    let before = workspace.read_with(cx, |w, _| w.shelf().area);
    cx.update(|window, cx| {
        workspace.update(cx, |w, cx| w.show_area_here(1 - before, window, cx));
    });
    workspace.read_with(cx, |w, _| {
        assert!(w.is_on_the_right());
        assert_eq!(w.shelf().area, 1 - before);
    });
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.close_half(window, cx)));
    cx.simulate_input("hâlâ yazılıyor");
    workspace.read_with(cx, |w, cx| {
        assert!(!w.is_split());
        assert_eq!(w.composer().read(cx).value().as_ref(), "hâlâ yazılıyor");
    });
}

#[gpui_kit::test]
fn thinking_and_a_call_show_while_they_are_written(cx: &mut TestAppContext) {
    const CLAUDE: &str = r#"read -r question
part() { echo "{\"type\":\"stream_event\",\"event\":{\"type\":\"content_block_$1\",$2}}"; }
part delta '"delta":{"type":"thinking_delta","thinking":"Önce dosyaya "}'
part delta '"delta":{"type":"thinking_delta","thinking":"bakayım."}'
part start '"content_block":{"type":"tool_use","id":"w","name":"Write","input":{}}'
part delta '"delta":{"type":"input_json_delta","partial_json":"{\"file_path\": \"/a/b.txt\", \"content\": \"bir"}'
while [ ! -e "$(dirname "$0")/devam" ]; do sleep 0.05; done
echo '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"w","name":"Write","input":{"file_path":"/a/b.txt","content":"bir iki"}}]}}'
echo '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"w","content":"ok"}]}}'
echo '{"type":"result","subtype":"success","result":"bitti"}'"#;
    let (world, workspace, cx) = open(cx, CLAUDE, &[Provider::Claude]);
    workspace.update(cx, |w, cx| {
        assert!(w.send("yaz".into(), vec![Provider::Claude], cx))
    });
    let steps = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        workspace.read_with(cx, |w, _| w.jobs()[0].turns[0].answers[0].steps.clone())
    };
    let started = std::time::Instant::now();
    while steps(cx).last().is_none_or(|step| step.what.is_empty()) {
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(20));
    }
    let half = steps(cx);
    assert_eq!(half.len(), 2);
    assert_eq!(half[0].detail, "Önce dosyaya bakayım.");
    assert!(!half[0].running);
    assert_eq!((half[1].what.as_str(), half[1].running), ("b.txt", true));
    assert!(cx.debug_bounds("thought").is_some());
    fs::write(world.store.root().join("devam"), "").unwrap();
    settle(&workspace, cx);
    let whole = steps(cx);
    assert_eq!(whole.len(), 2);
    assert_eq!(whole[1].detail, "/a/b.txt\n\nbir iki");
    assert!(!whole[1].running);
}

#[gpui_kit::test]
fn the_limits_open_from_the_ring_and_close_with_escape(cx: &mut TestAppContext) {
    let (_world, workspace, cx) = open(cx, ANSWERS, &[Provider::Claude]);
    cx.update(|_, cx| ui::bind_keys(cx));
    cx.run_until_parked();
    let ring = cx.debug_bounds("limits").unwrap().center();
    cx.simulate_click(ring, Modifiers::default());
    cx.run_until_parked();
    assert!(cx.debug_bounds("limits-menu").is_some());
    cx.simulate_keystrokes("escape");
    workspace.read_with(cx, |w, _| assert_eq!(w.menu(), None));
    cx.simulate_keystrokes("cmd-shift-l");
    workspace.read_with(cx, |w, _| assert_eq!(w.menu(), Some(ui::Menu::Limits)));
}

#[gpui_kit::test]
fn a_suggested_swarm_starts_from_its_chat_and_reports_back(cx: &mut TestAppContext) {
    const AGENT: &str = r#"said=$(cat)
echo "$said" >> "$(dirname "$0")/duyulan"
echo '{"type":"thread.started","thread_id":"t1"}'
case "$said" in
*"Bir swarm"*) ;;
*öner*) echo '{"type":"item.started","item":{"id":"s","type":"mcp_tool_call","server":"masa","tool":"swarm_oner","arguments":{"hedef":"testleri düzelt","chatgpt":3}}}'
echo '{"type":"item.completed","item":{"id":"s","type":"mcp_tool_call","server":"masa","tool":"swarm_oner","result":{"content":[{"type":"text","text":"gösterildi"}]},"status":"completed"}}';;
esac
echo '{"type":"item.completed","item":{"type":"agent_message","text":"merhaba"}}'
echo '{"type":"turn.completed"}'"#;
    let (world, workspace, cx) = open(cx, AGENT, &[Provider::Chatgpt]);
    workspace.update(cx, |w, cx| {
        assert!(w.send("swarm öner".into(), vec![Provider::Chatgpt], cx))
    });
    settle(&workspace, cx);
    let chat = workspace.read_with(cx, |w, _| w.selected().unwrap().to_string());
    assert!(cx.debug_bounds("swarm").is_some());
    click(cx, "start-suggested");
    workspace.read_with(cx, |w, _| {
        assert_ne!(w.selected(), Some(chat.as_str()));
        let swarm = w.jobs().iter().find_map(|job| job.swarm.as_ref()).unwrap();
        assert_eq!(swarm.goal, "testleri düzelt");
        assert_eq!(swarm.from.as_ref().unwrap().job, chat);
        assert_eq!(w.jobs().iter().filter(|j| j.under.is_some()).count(), 3);
    });
    settle(&workspace, cx);
    until(&workspace, cx, |w| {
        let chat = w.jobs().iter().find(|job| job.id == chat).unwrap();
        chat.untold
            .iter()
            .any(|text| text.contains("testleri düzelt"))
    });
    let heard = fs::read_to_string(world.store.root().join("duyulan")).unwrap();
    assert!(heard.contains("BU HEDEFİN ÇIKTIĞI SOHBET"), "{heard}");
    assert!(heard.contains("swarm öner"));
    cx.update(|window, cx| workspace.update(cx, |w, cx| w.select(Some(chat.clone()), window, cx)));
    click(cx, "start-suggested");
    workspace.read_with(cx, |w, _| {
        assert_ne!(w.selected(), Some(chat.as_str()));
        assert_eq!(w.jobs().iter().filter(|j| j.swarm.is_some()).count(), 1);
    });
}

#[gpui_kit::test]
fn the_next_start_shows_the_same_screen(cx: &mut TestAppContext) {
    let (world, workspace, first) = open(cx, ANSWERS, &[Provider::Chatgpt]);
    workspace.update(first, |w, cx| {
        assert!(w.send("soru".into(), vec![Provider::Chatgpt], cx));
    });
    settle(&workspace, first);
    first.simulate_input("sohbette yarım");
    first.update(|window, cx| workspace.update(cx, |w, cx| w.toggle_split(window, cx)));
    redraw(&workspace, first);
    let see = |w: &Workspace, cx: &gpui_kit::App| {
        let shown: Vec<_> = w.shown().into_iter().map(String::from).collect();
        let text = w.composer().read(cx).value().to_string();
        (w.is_split(), w.is_on_the_right(), shown, text)
    };
    click(first, "half-1");
    first.simulate_input("sağda yarım");
    let before = workspace.read_with(first, see);
    first.update(|window, cx| {
        workspace.update(cx, |w, cx| {
            w.open_settings(window, cx);
            w.leave(Some(window), cx)
        })
    });

    let (_store, again, cx) = start(
        cx,
        world._dir.path(),
        &world._runtime,
        ANSWERS,
        &[Provider::Chatgpt],
    );
    cx.update(|window, cx| again.update(cx, |w, cx| w.come_back(window, cx)));
    cx.run_until_parked();
    assert_eq!(again.read_with(cx, see), before);
    assert!(again.read_with(cx, |w, _| w.page_is_open()));
    cx.update(|window, cx| {
        again.update(cx, |w, cx| {
            let here = w.selected().map(String::from);
            w.select(here, window, cx)
        })
    });
    redraw(&again, cx);
    click(cx, "half-0");
    let left = again.read_with(cx, see);
    assert_eq!(left.3, "sohbette yarım");
}

#[gpui_kit::test]
fn work_cut_by_closing_goes_on_but_not_twice(cx: &mut TestAppContext) {
    let (world, workspace, first) = open(cx, HANGS, &[Provider::Chatgpt]);
    workspace.update(first, |w, cx| {
        assert!(w.send("uzun iş".into(), vec![Provider::Chatgpt], cx));
        assert!(w.send("bunu da yap".into(), vec![Provider::Chatgpt], cx));
        w.leave(None, cx);
    });
    let root = world._dir.path();
    let (runtime, agents) = (&world._runtime, &[Provider::Chatgpt]);
    let (store, again, second) = start(cx, root, runtime, ANSWERS, agents);
    second.update(|window, cx| again.update(cx, |w, cx| w.come_back(window, cx)));
    again.read_with(second, |w, _| assert!(w.jobs()[0].is_running()));
    settle(&again, second);
    again.read_with(second, |w, _| {
        let job = &w.jobs()[0];
        let answer = &job.turns[0].answers[0];
        assert_eq!((job.turns.len(), job.queue.len()), (1, 0));
        assert_eq!(answer.status, AnswerStatus::Done);
        assert!(answer.text.ends_with("merhaba"));
        assert!(answer.steps.iter().any(|step| step.what == "bunu da yap"));
    });

    // The app broke down right after it took the work up.
    let mut job = store.jobs().unwrap().0.remove(0);
    job.turns[0].answers[0].status = AnswerStatus::Running;
    job.queue.push("söylenmeyen".into());
    store.save_job(&job).unwrap();
    second.update(|window, cx| again.update(cx, |w, cx| w.keep_screen(Some(window), cx)));
    let (_, third, cx) = start(cx, root, runtime, ANSWERS, agents);
    cx.update(|window, cx| third.update(cx, |w, cx| w.come_back(window, cx)));
    third.read_with(cx, |w, cx| {
        assert!(!w.jobs()[0].is_running());
        assert_eq!(
            w.jobs()[0].turns[0].answers[0].status,
            AnswerStatus::Stopped
        );
        assert!(w.composer().read(cx).value().contains("söylenmeyen"));
    });
}
