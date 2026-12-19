#![deny(clippy::disallowed_methods)]
#![deny(clippy::disallowed_macros)]
#![deny(clippy::disallowed_types)]

pub mod active_threads;
mod backup;
mod chatgpt_response_json;
pub mod cli;
pub mod codex_app_server_process;
pub mod codex_app_server_stdio;
mod codex_app_server_websocket;
mod codex_state;
#[cfg(all(windows, feature = "dot-gate1"))]
mod dot_gate1;
mod dot_gate1_config;
#[cfg(feature = "dot-jobs")]
pub mod dot_jobs;
pub mod elapsed_duration;
mod inventory;
pub mod logging_init;
pub mod telemetry;
pub mod usage;
#[cfg(windows)]
mod windows_startup;

use crate::cli::Cli;
use chrono::DateTime;
use chrono::Local;
use chrono::Utc;
use std::env::args_os;
use std::io::IsTerminal;
use std::io::{self};
use std::time::Instant;
use teamy_cancellation::CtrlCHandler;

fn version() -> String {
    let built_at = option_env!("BUILD_TIMESTAMP_UNIX")
        .and_then(|value| value.parse::<i64>().ok())
        .and_then(|timestamp| DateTime::<Utc>::from_timestamp(timestamp, 0))
        .map_or_else(
            || "unknown build time".to_owned(),
            |timestamp| {
                timestamp
                    .with_timezone(&Local)
                    .format("%Y-%m-%d %H:%M:%S %Z")
                    .to_string()
            },
        );

    format!(
        "{} (repo {}, branch {}, rev {}, worktree {}, built {})",
        env!("CARGO_PKG_VERSION"),
        env!("GIT_REPOSITORY_URL"),
        env!("GIT_BRANCH"),
        env!("GIT_REVISION"),
        env!("GIT_WORKTREE_STATUS"),
        built_at,
    )
}

/// Run the Teamy Codex CLI.
///
/// # Errors
///
/// Returns an error when logging, cancellation, command execution, or output
/// rendering fails.
///
/// # Panics
///
/// Panics if the CLI schema is invalid.
pub fn main() -> eyre::Result<()> {
    color_eyre::install()?;
    let cancellation_token = CtrlCHandler::default().install()?;

    #[cfg(windows)]
    {
        let _ = windows_startup::enable_ansi_support();
        windows_startup::warn_if_utf8_not_enabled();
    };

    let version = version();
    let cli: Cli = figue::Driver::new(
        figue::builder::<Cli>()
            .expect("schema should be valid")
            .cli(move |cli| cli.args_os(args_os().skip(1)).strict())
            .help(move |help| {
                help.version(version)
                    .include_implementation_source_file(true)
                    .include_implementation_github_url("TeamDman/teamy-codex", env!("GIT_REVISION"))
            })
            .build(),
    )
    .run()
    .unwrap();

    let _stop_after_duration_thread = cli
        .global_args
        .stop_after
        .start_stop_after_duration_thread(cancellation_token.clone())?;

    #[cfg(feature = "telemetry")]
    let terminal_capture = matches!(&cli.command, cli::CliCommand::Telemetry(_))
        .then(telemetry::terminal_capture::TerminalCapture::install);
    #[cfg(feature = "telemetry")]
    logging_init::init_logging_with_capture(
        &cli.global_args,
        cancellation_token.clone(),
        terminal_capture.clone(),
    )?;
    #[cfg(not(feature = "telemetry"))]
    logging_init::init_logging(&cli.global_args, cancellation_token.clone())?;

    let command_name = match &cli.command {
        cli::CliCommand::AppServer(_) => "app-server",
        cli::CliCommand::Backup(_) => "backup",
        cli::CliCommand::Chatgpt(_) => "chatgpt",
        cli::CliCommand::Thread(_) => "thread",
        cli::CliCommand::Usage(_) => "usage",
        #[cfg(feature = "telemetry")]
        cli::CliCommand::Telemetry(_) => "telemetry",
        cli::CliCommand::Dashboard(_) => "dashboard",
        cli::CliCommand::DotGate1(_) => "dot-gate1",
        #[cfg(feature = "dot-jobs")]
        cli::CliCommand::DotJobs(_) => "dot-jobs",
    };
    let _command_span = tracing::info_span!("command", command = command_name).entered();
    tracing::debug!(command = command_name, "Dispatching command");
    let requested_output_format = cli.global_args.output_format;
    let started = Instant::now();
    let result = cancellation_token.with_scope(|cancellation| {
        let output = cli.invoke(&cancellation)?;
        let threshold = output.elapsed_duration_warn_threshold;
        let result = (|| {
            cancellation.bail_if_cancelled()?;
            let stdout = io::stdout();
            let stdout_is_terminal = stdout.is_terminal();
            output.emit_to(
                &mut stdout.lock(),
                requested_output_format,
                stdout_is_terminal,
                &cancellation,
            )?;
            cancellation.bail_if_cancelled()?;
            Ok(())
        })();
        elapsed_duration::warn_if_exceeded(command_name, started.elapsed(), threshold);
        result
    });
    #[cfg(feature = "telemetry")]
    if let Some(capture) = terminal_capture {
        capture.finish(io::stderr())?;
    }
    tracing::debug!(
        command = command_name,
        success = result.is_ok(),
        "Command completed"
    );
    result
}
