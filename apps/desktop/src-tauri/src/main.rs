// Prevents an additional console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(err) = papyrion_desktop::run() {
        tracing::error!(error = %err, "papyrion-desktop exited with an error");
        std::process::exit(1);
    }
}
