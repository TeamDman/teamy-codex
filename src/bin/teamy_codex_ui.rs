#[cfg(windows)]
use teamy_codex::telemetry::tray_child;
fn main() -> eyre::Result<()> {
    tray_child::main()
}

#[cfg(not(windows))]
fn main() -> eyre::Result<()> {
    eyre::bail!("the tray UI requires Windows")
}
