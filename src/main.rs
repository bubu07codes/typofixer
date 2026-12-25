#![cfg_attr(windows, windows_subsystem = "windows")]

mod corrector;

#[cfg(windows)]
mod tray_ui;
#[cfg(windows)]
mod win_hook;

fn main() {
    #[cfg(windows)]
    win_hook::run();

    #[cfg(not(windows))]
    {
        eprintln!("typofixer is a Windows desktop application (WH_KEYBOARD_LL + SendInput).");
        eprintln!("Build on Windows with: cargo build --release");
        eprintln!("Run core corrector tests with: cargo test");
    }
}
