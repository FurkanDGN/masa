extern crate gpui_kit as gpui;

pub mod agents;
pub mod alarm;
pub mod approval;
pub mod attach;
pub mod behind;
pub mod beyin;
pub mod bridge;
pub mod catalog;
pub mod door;
pub mod figure;
pub mod follow;
pub mod gemini;
pub mod guard;
pub mod icons;
pub mod island;
pub mod limits;
pub mod link;
pub mod live;
pub mod login;
pub mod mascot;
pub mod mcp;
pub mod model;
pub mod models;
pub mod permits;
pub mod scan;
pub mod shelf;
pub mod shown;
pub mod store;
pub mod talk;
pub mod texts;
pub mod trace;
pub mod ui;
pub mod watch;

/// macOS lets a program that starts at the same moment inherit another one's pipes, and the
/// other then waits for an end that does not come. So they start one after another.
pub(crate) fn start(
    command: &mut tokio::process::Command,
) -> std::io::Result<tokio::process::Child> {
    alone(|| command.spawn())
}

pub(crate) fn alone<T>(start: impl FnOnce() -> T) -> T {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|broken| broken.into_inner());
    start()
}

/// Runs to the end and gives what was said. Dropping it stops the program.
pub(crate) async fn output(
    command: &mut tokio::process::Command,
) -> std::io::Result<std::process::Output> {
    use std::process::Stdio;
    let piped = command.stdout(Stdio::piped()).stderr(Stdio::piped());
    start(piped.kill_on_drop(true))?.wait_with_output().await
}
