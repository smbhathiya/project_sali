#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cleaner;
mod format;
mod icon;
mod monitor;

fn main() {
    println!("Sali {}", env!("CARGO_PKG_VERSION"));
}
