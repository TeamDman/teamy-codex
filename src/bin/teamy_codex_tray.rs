#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
use teamy_codex::telemetry::tray_app;
fn main() -> eyre::Result<()> {
    tray_app::main()
}

#[cfg(not(windows))]
fn main() -> eyre::Result<()> {
    eyre::bail!("the tray application requires Windows")
}
