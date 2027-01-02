#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod care;
mod claude;
mod clipboard;
mod cleaner;
mod clock;
mod control;
mod focus;
mod format;
mod helper;
mod lan;
mod microphone;
mod memo;
mod monitor;
mod notes;
mod registry;
mod sensors;
mod shell;
mod sound;
mod speed;
mod tools;
mod ui;
mod update;
mod vault;
mod voice;
mod voice_model;
mod week;
mod whisper;
mod windows;

fn main() -> eframe::Result {
    // The Claude CLI starts this program again as its tool helper.
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        let _ = bridge::run_mcp();
        return Ok(());
    }
    if let (Some(kind @ ("--ears" | "--voice")), Some(folder)) =
        (std::env::args().nth(1).as_deref(), std::env::args_os().nth(2))
    {
        let _ = helper::serve(kind, folder.as_ref());
        return Ok(());
    }
    if !windows::is_first_instance() {
        windows::call_first_instance();
        return Ok(());
    }
    eframe::run_native(
        "Sali",
        ui::options(),
        Box::new(|cc| Ok(Box::new(ui::App::new(cc)?))),
    )
}
