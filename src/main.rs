#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod icon;

fn main() {
    println!("Sali {}", env!("CARGO_PKG_VERSION"));
}
