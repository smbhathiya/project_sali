#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod claude;
mod cleaner;
mod clock;
mod format;
mod lan;
mod microphone;
mod monitor;
mod notes;
mod shell;
mod tools;
mod ui;
mod update;
mod vault;
mod voice;
mod whisper;
mod windows;

fn main() -> eframe::Result {
    // The Claude CLI starts this program again as its tool helper.
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        let _ = bridge::run_mcp();
        return Ok(());
    }
    if !windows::is_first_instance() {
        return Ok(());
    }
    eframe::run_native(
        "Sali",
        ui::options(),
        Box::new(|cc| Ok(Box::new(ui::App::new(cc)?))),
    )
}
