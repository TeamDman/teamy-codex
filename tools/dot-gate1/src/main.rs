#[cfg(windows)]
mod cli;
#[cfg(windows)]
mod config;
#[cfg(windows)]
mod tunnel;
#[cfg(windows)]
#[path = "../../../src/dot_jobs/wake_settings.rs"]
mod wake_settings;

#[cfg(windows)]
#[tokio::main(flavor = "current_thread")]
async fn main() -> eyre::Result<()> {
    cli::DotGate1Cli::parse().invoke().await
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    std::process::ExitCode::FAILURE
}
