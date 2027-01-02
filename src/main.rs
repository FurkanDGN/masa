use anyhow::Result;
use gpui_kit::*;
use masa::{
    agents::{self, Agents},
    beyin, bridge,
    door::Door,
    guard, live, scan,
    store::{Settings, Store},
    texts::to_user,
    trace,
    ui::{self, Backend, Screen, Workspace},
};
use std::{os::unix::process::CommandExt as _, path::Path, process::Command};

fn system_reduces_motion() -> bool {
    Command::new("/usr/bin/defaults")
        .args(["read", "com.apple.universalaccess", "reduceMotion"])
        .output()
        .is_ok_and(|out| out.stdout.trim_ascii() == b"1")
}

fn become_shell(root: &Path, line: &str) -> std::io::Error {
    let command = trace::claude_command(line).map(|(_, command, _)| command);
    let folder = std::env::current_dir().unwrap_or_default();
    let settings = Settings::at(root);
    let asked = command.as_deref().unwrap_or(line);
    let why = scan::stops(asked, &folder, &settings).or_else(|| guard::stops(root, asked));
    if let Some(why) = why {
        eprintln!("{why}");
        std::process::exit(1);
    }
    if line.contains("/snapshot-bash-") {
        return Command::new("/bin/bash").args(["-c", line]).exec();
    }
    let traced = match &command {
        Some(_) => trace::wrap_claude(line),
        None => trace::wrap(line),
    };
    let told = command.as_deref().unwrap_or(line);
    let line = live::tell(traced.as_deref().unwrap_or(line), told);
    let mut shell = Command::new("/bin/zsh");
    if std::env::var_os(agents::LOGIN).is_some() {
        shell.arg("-l");
    }
    shell
        .env_remove(agents::LOGIN)
        .env_remove("ZDOTDIR")
        .args(trace::ZSH)
        .arg(line)
        .exec()
}

fn main() -> Result<()> {
    let mut called = std::env::args();
    let name = called.next().unwrap_or_default();
    if let (true, Some(line)) = (Path::new(&name).ends_with(agents::SHELL), called.next()) {
        return Err(become_shell(Path::new(&name).parent().unwrap_or(Path::new("")), &line).into());
    }
    let runtime = tokio::runtime::Runtime::new()?;
    if std::env::args().nth(1).as_deref() == Some("kapi") {
        let served = match std::env::var_os(bridge::WAY) {
            Some(socket) => runtime.block_on(bridge::cross(Path::new(&socket))),
            None => runtime.block_on(Door::from_env()?.serve()),
        };
        // A pending stdin read would block normal shutdown.
        runtime.shutdown_background();
        return served;
    }
    if let (Some("simge"), Some(file)) =
        (std::env::args().nth(1).as_deref(), std::env::args().nth(2))
    {
        return Ok(masa::mascot::icon().save(file)?);
    }
    let root = Store::default_root()?;
    if std::env::args().nth(1).as_deref() == Some("araclar") {
        return runtime.block_on(masa::door::learn_tools(&root));
    }
    let store = Store::open(root.clone())?;
    let Some(_claim) = store.claim()? else {
        anyhow::bail!(to_user::ALREADY_OPEN);
    };
    store.tidy();
    let screen = Screen::load(&root);
    let backend = Backend {
        store,
        agents: Agents::find(root),
        runtime: runtime.handle().clone(),
        installed_vault: beyin::find_installed(),
    };
    gpui_kit::application()
        .with_assets(assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.set_reduce_motion(system_reduces_motion());
            ui::bind_keys(cx);
            let usual = || WindowBounds::centered(None, size(px(1120.), px(760.)), cx);
            let (bounds, display) = screen.window(cx).unzip();
            let options = WindowOptions {
                window_bounds: Some(bounds.unwrap_or_else(usual)),
                display_id: display,
                window_min_size: Some(size(px(720.), px(480.))),
                titlebar: Some(TitlebarOptions {
                    title: Some(to_user::APP.into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                ui::follow_system(window, cx);
                window.observe_window_appearance(ui::follow_system).detach();
                cx.new(|cx| {
                    let mut workspace = Workspace::new(backend, window, cx);
                    workspace.come_back(window, cx);
                    workspace.start_helper(cx);
                    workspace.listen_for_clicks(window, cx);
                    workspace.start_island(window, cx);
                    workspace
                })
            })
            .detach_and_log_err(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
        });
    Ok(())
}
