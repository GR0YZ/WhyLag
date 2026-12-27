#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(windows, test))]
mod history;
#[cfg(windows)]
mod monitor;
#[cfg(windows)]
mod ui;
#[cfg(any(windows, test))]
mod update;

#[cfg(windows)]
fn main() {
    ui::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("WhyLag requires Windows 10 or 11 (x64).");
    std::process::exit(1);
}
