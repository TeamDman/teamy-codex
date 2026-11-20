use crate::cli::global_args::GlobalArgs;
#[cfg(feature = "telemetry")]
use crate::telemetry::terminal_capture::TerminalCapture;
use chrono::Local;
use eyre::bail;
use std::fmt::Display;
use std::fs::File;
use std::fs::create_dir_all;
use std::io::stderr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use teamy_cancellation::CancellationToken;
use teamy_tracing::Diagnostics;
use teamy_tracing::FacetJson;
use teamy_tracing::json_layer;
use tracing::Metadata;
use tracing::debug;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::Registry;
use tracing_subscriber::filter::FilterExt;
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::fmt::layer;
use tracing_subscriber::fmt::writer::BoxMakeWriter;
use tracing_subscriber::prelude::*;
use tracing_subscriber::util::SubscriberInitExt;

fn exclude_tracy_frame_mark(meta: &Metadata<'_>) -> bool {
    meta.fields().field("tracy.frame_mark").is_none()
}

fn default_log_filter(global_args: &GlobalArgs) -> eyre::Result<EnvFilter> {
    if let Some(filter) = global_args.log_filter.as_ref() {
        if global_args.debug {
            bail!("cannot specify log filter with --debug");
        }
        return EnvFilter::builder().parse(filter).map_err(Into::into);
    }

    let own_level = if global_args.debug { "debug" } else { "info" };
    EnvFilter::builder()
        .parse(format!("warn,teamy_codex={own_level}"))
        .map_err(Into::into)
}

#[cfg(any(feature = "tracy", test))]
fn tracy_log_filter_directives() -> [&'static str; 7] {
    [
        "trace",
        "cranelift_codegen=warn",
        "cranelift_frontend=warn",
        "cranelift_jit=warn",
        "cranelift_native=warn",
        "regalloc2=warn",
        "wasmtime=warn",
    ]
}

#[cfg(all(feature = "tracy", not(test)))]
fn tracy_log_filter() -> eyre::Result<EnvFilter> {
    EnvFilter::builder()
        .parse(tracy_log_filter_directives().join(","))
        .map_err(Into::into)
}

/// Initialize human, structured, cancellation, and optional Tracy logging.
///
/// # Errors
///
/// Returns an error when a requested log file cannot be created or a filter is invalid.
///
/// # Panics
///
/// Panics if the JSON log writer mutex cannot be locked or its file handle cannot be cloned.
pub fn init_logging(
    global_args: &GlobalArgs,
    cancellation_token: CancellationToken,
) -> eyre::Result<()> {
    #[cfg(feature = "telemetry")]
    return init_logging_with_capture(global_args, cancellation_token, None);
    #[cfg(not(feature = "telemetry"))]
    init_logging_inner(
        global_args,
        cancellation_token,
        BoxMakeWriter::new(stderr),
        true,
    )
}

#[cfg(feature = "telemetry")]
/// Initialize ordinary logging with an optional inline-terminal human sink.
///
/// # Errors
/// Returns an error when a requested log file cannot be created or a filter is invalid.
pub fn init_logging_with_capture(
    global_args: &GlobalArgs,
    cancellation_token: CancellationToken,
    capture: Option<TerminalCapture>,
) -> eyre::Result<()> {
    let ansi = capture.is_none();
    let writer = match capture {
        Some(capture) => BoxMakeWriter::new(capture),
        None => BoxMakeWriter::new(stderr),
    };
    init_logging_inner(global_args, cancellation_token, writer, ansi)
}

#[expect(
    clippy::disallowed_macros,
    reason = "The requested tracing subscriber could not be installed"
)]
fn report_logging_init_failure(error: &dyn Display) {
    eprintln!("Failed to initialize tracing subscriber: {error}");
}

fn init_logging_inner(
    global_args: &GlobalArgs,
    cancellation_token: CancellationToken,
    human_writer: BoxMakeWriter,
    ansi: bool,
) -> eyre::Result<()> {
    let subscriber = Registry::default();
    let stderr_layer = layer()
        .with_file(cfg!(debug_assertions))
        .with_line_number(cfg!(debug_assertions))
        .with_target(true)
        .with_writer(human_writer)
        .pretty()
        .without_time();
    let stderr_layer = if ansi {
        stderr_layer
    } else {
        stderr_layer.with_ansi(false)
    };
    let stderr_layer = stderr_layer
        .with_filter(default_log_filter(global_args)?.and(filter_fn(exclude_tracy_frame_mark)));
    let subscriber = subscriber.with(stderr_layer);
    let subscriber = subscriber.with(
        global_args
            .stop_after
            .stop_after_span_layer(cancellation_token),
    );

    let json_log_path = match global_args.log_file.as_ref() {
        None => None,
        Some(path) if PathBuf::from(path).is_dir() => {
            let timestamp = Local::now().format("%Y-%m-%d_%H-%M-%S");
            Some(PathBuf::from(path).join(format!("log_{timestamp}.ndjson")))
        }
        Some(path) => Some(PathBuf::from(path)),
    };

    let json_layer = if let Some(ref json_log_path) = json_log_path {
        if let Some(parent) = json_log_path.parent() {
            create_dir_all(parent)?;
        }
        let file = Arc::new(Mutex::new(File::create(json_log_path)?));
        let json_writer = BoxMakeWriter::new(move || {
            file.lock()
                .expect("failed to lock json log file")
                .try_clone()
                .expect("failed to clone json log file handle")
        });
        let diagnostics = Diagnostics::default();
        Some(
            json_layer(json_writer, diagnostics.clone())
                .event_format(
                    FacetJson::default()
                        .with_diagnostics(diagnostics)
                        .with_file(true)
                        .with_target(false)
                        .with_line_number(true),
                )
                .with_filter(
                    default_log_filter(global_args)?.and(filter_fn(exclude_tracy_frame_mark)),
                ),
        )
    } else {
        None
    };
    let subscriber = subscriber.with(json_layer);

    #[cfg(all(feature = "tracy", not(test)))]
    let subscriber =
        subscriber.with(tracing_tracy::TracyLayer::default().with_filter(tracy_log_filter()?));

    if let Err(error) = subscriber.try_init() {
        report_logging_init_failure(&error);
        return Ok(());
    }

    #[cfg(all(feature = "tracy", not(test)))]
    tracing::info!(
        "Tracy profiling layer added, memory usage will increase until a client is connected"
    );
    debug!(
        ?json_log_path,
        debug = global_args.debug,
        "Tracing initialized"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_log_filter_does_not_change_tracy_trace_filter() {
        let global_args = GlobalArgs {
            log_filter: Some(String::from("error")),
            ..GlobalArgs::default()
        };
        default_log_filter(&global_args).expect("human log filter should parse");
        assert_eq!(tracy_log_filter_directives()[0], "trace");
    }
}
