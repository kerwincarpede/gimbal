#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Some(code) = nimble_lib::manager::dispatch() {
        std::process::exit(code);
    }
    nimble_lib::run()
}
