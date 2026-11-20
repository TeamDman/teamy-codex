//! Explicit Windows tray entry point. Native baseline copied from teamy-rust-cli
//! commit 454ab86; this module contains Codex-specific routing and lifecycle.
mod tray_control;
mod tray_event_source;
mod tray_options;

use super::terminal_capture::TerminalCapture;
use super::tray_owner;
use super::windows_foundation::ConsoleState;
use super::windows_foundation::native::NativeDesktopBackend;
use crate::cli::global_args::GlobalArgs;
use crate::logging_init::init_logging_with_capture;
use eyre::Context;
use eyre::Result;
use eyre::bail;
use std::env::args_os;
use std::io;
use teamy_cancellation::CancellationToken;
use tokio::runtime::Builder;
pub use tray_control::TrayControl;
pub use tray_event_source::TrayEventSource;
pub use tray_event_source::TrayEventSource as EventSource;
pub use tray_options::TrayOptions;

/// Run the dedicated, explicitly launched tray executable.
/// # Errors
/// Returns startup, receiver, logging or cleanup failures.
pub fn main() -> Result<()> {
    let options = TrayOptions::parse(args_os().skip(1))?;
    let (backend, events) = NativeDesktopBackend::new(None, 64)?;
    let mut control = TrayControl::new(backend, events, ConsoleState::Unavailable);
    let capture = TerminalCapture::install();
    let result = (|| {
        let cancellation = CancellationToken::new();
        let global_args = GlobalArgs {
            log_file: options.log_file.clone(),
            ..GlobalArgs::default()
        };
        init_logging_with_capture(&global_args, cancellation.clone(), Some(capture.clone()))?;
        control.activate().wrap_err("start tray")?;
        let runtime = Builder::new_multi_thread().enable_all().build()?;
        runtime.block_on(tray_owner::run(&options, &capture, &mut control))
    })();
    let shutdown = control.shutdown().wrap_err("restore console and stop tray");
    if let Err(error) = &result {
        tracing::error!(error = %error, "tray application failed");
    }
    if let Err(error) = &shutdown {
        tracing::error!(error = %error, "tray shutdown failed");
    }
    let replay = capture
        .finish(io::sink())
        .wrap_err("finish process log capture");
    let errors = [
        ("application", result),
        ("shutdown", shutdown),
        ("replay", replay),
    ]
    .into_iter()
    .filter_map(|(stage, result)| result.err().map(|error| format!("{stage}: {error:#}")))
    .collect::<Vec<_>>();
    if !errors.is_empty() {
        bail!("{}", errors.join("; "));
    }
    Ok(())
}
