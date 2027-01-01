#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod claude;
mod cleaner;
mod format;
mod icon;
mod monitor;
mod tools;
mod windows;

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        let _ = bridge::run_mcp();
    }
}
