use anyhow::Result;
use gpui_kit::{component::Theme, *};
use masa::{
    agents::Agents,
    beyin,
    door::Door,
    store::Store,
    texts::to_user,
    ui::{self, Backend, Workspace},
};
use std::process::Command;

fn system_reduces_motion() -> bool {
    Command::new("/usr/bin/defaults")
        .args(["read", "com.apple.universalaccess", "reduceMotion"])
        .output()
        .is_ok_and(|out| out.stdout.trim_ascii() == b"1")
}

fn main() -> Result<()> {
    let runtime = tokio::runtime::Runtime::new()?;
    if std::env::args().nth(1).as_deref() == Some("kapi") {
        let served = runtime.block_on(Door::from_env()?.serve());
        // A read of the input that is still waiting would hold up an ordinary end.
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
    let backend = Backend {
        store,
        agents: Agents::find(root),
        runtime: runtime.handle().clone(),
        installed_vault: beyin::find_installed(),
    };
    gpui_kit::application()
        .with_assets(assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.set_reduce_motion(system_reduces_motion());
            ui::bind_keys(cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(1120.), px(760.)), cx)),
                window_min_size: Some(size(px(720.), px(480.))),
                titlebar: Some(TitlebarOptions {
                    title: Some(to_user::APP.into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                Theme::sync_system_appearance(Some(window), cx);
                window
                    .observe_window_appearance(|window, cx| {
                        Theme::sync_system_appearance(Some(window), cx)
                    })
                    .detach();
                cx.new(|cx| {
                    let mut workspace = Workspace::new(backend, window, cx);
                    workspace.wake_helper(cx);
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
