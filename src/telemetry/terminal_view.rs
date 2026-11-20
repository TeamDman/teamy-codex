//! Terminal-first OTLP overview. Incoming records are not re-emitted as tracing events.
mod always_visible_terminal;
mod telemetry_cursor;
mod telemetry_detail_cache;
mod telemetry_tool_call_link;
mod terminal_control;
mod terminal_render;
mod terminal_state;

use crate::telemetry::terminal_capture::TerminalCapture;
use crate::telemetry::terminal_foundation::InlineTerminal;
pub use crate::telemetry::terminal_foundation::print_above;
use crate::telemetry::terminal_navigation::Navigation;
use crate::telemetry::terminal_navigation::Screen;
use always_visible_terminal::AlwaysVisibleTerminal;
use crossterm::event::Event;
use crossterm::event::KeyCode;
use crossterm::event::KeyEventKind;
use crossterm::event::KeyModifiers;
use crossterm::event::{self};
use eyre::Context;
use eyre::ContextCompat;
use eyre::Result;
use eyre::bail;
use ratatui::widgets::Paragraph;
use std::fs::File;
use std::fs::OpenOptions;
use std::io::BufWriter;
use std::io::IsTerminal;
use std::io::Write;
use std::io::stderr;
use std::io::stdin;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use teamy_cancellation::CancellationScope;
use teamy_tracing::telemetry::RecordStore;
use teamy_tracing::telemetry::StoreStats;
use teamy_tracing::telemetry::otlp_http::Receiver;
use teamy_tracing::telemetry::otlp_http::ReceiverLimits;
pub use telemetry_cursor::TelemetryCursor;
pub use telemetry_detail_cache::TelemetryDetailCache;
pub use telemetry_detail_cache::TelemetryDetailCache as DetailCache;
pub use telemetry_tool_call_link::TelemetryToolCallLink;
pub use telemetry_tool_call_link::TelemetryToolCallLink as ToolLink;
pub use terminal_control::TerminalControl;
pub use terminal_render::detail_cache;
pub use terminal_render::detail_rows;
pub use terminal_render::detail_text;
pub use terminal_render::detail_update;
pub use terminal_render::event_summary;
pub use terminal_render::tool_link;
pub use terminal_render::write_event;
pub use terminal_state::TerminalState;
use tokio::time::timeout;

/// Preserve bounded process logs while the owned console is hidden.
#[must_use]
pub fn process_log_batch_limit(state: TerminalState) -> usize {
    if state == TerminalState::Visible {
        16
    } else {
        0
    }
}

/// Start a loopback collector only as part of this explicit command.
///
/// # Errors
/// Returns an error for terminal, bind, file, output or shutdown failures.
pub async fn run(
    port: u16,
    events_file: Option<&str>,
    cancellation: CancellationScope,
) -> Result<()> {
    run_controlled(port, events_file, cancellation, &mut AlwaysVisibleTerminal).await
}

/// Run the receiver while an optional host controls its owned terminal.
/// # Errors
/// Returns an error for terminal, host, bind, file, output or shutdown failures.
pub async fn run_controlled(
    port: u16,
    events_file: Option<&str>,
    cancellation: CancellationScope,
    control: &mut dyn TerminalControl,
) -> Result<()> {
    if !stdin().is_terminal() || !stderr().is_terminal() {
        bail!("telemetry requires interactive stdin and stderr");
    }
    let mut file = events_file
        .map(|path| OpenOptions::new().write(true).create_new(true).open(path))
        .transpose()
        .wrap_err("create telemetry events file")?
        .map(BufWriter::new);
    let store = Arc::new(Mutex::new(RecordStore::default()));
    let receiver = Receiver::bind_loopback(port, ReceiverLimits::default(), Arc::clone(&store))
        .await
        .wrap_err("bind OTLP receiver")?;
    let address = receiver.address();
    let result = run_terminal(address, &store, file.as_mut(), &cancellation, control);
    let shutdown = timeout(Duration::from_secs(15), receiver.shutdown())
        .await
        .wrap_err("OTLP receiver shutdown timed out")
        .and_then(|result| result.wrap_err("stop OTLP receiver"));
    let mut cursor = result?;
    shutdown?;
    let (remaining, stats) = {
        let store = store
            .lock()
            .map_err(|_poisoned| eyre::eyre!("telemetry store poisoned"))?;
        (cursor.take(&store), store.stats())
    };
    let mut stderr = stderr().lock();
    for record in &remaining {
        if let Some(file) = file.as_mut() {
            write_event(file, record)?;
        }
        writeln!(stderr, "{}", event_summary(record)).wrap_err("display final telemetry")?;
    }
    let (_, dropped_logs) = TerminalCapture::current()
        .context("terminal log capture not installed")?
        .snapshot_limit(0)?;
    writeln!(stderr, "OTLP listener stopped. Accepted: {}  Evicted: {}  Rejected: {}  Missed before display: {}  Upstream truncated: {}  Process logs evicted: {}", stats.accepted, stats.evicted, stats.rejected_oversize, cursor.missed, stats.upstream_truncated, dropped_logs)
    .wrap_err("display final telemetry totals")?;
    if let Some(file) = file.as_mut() {
        file.flush().wrap_err("flush telemetry events file")?;
    }
    Ok(())
}

fn run_terminal(
    address: SocketAddr,
    store: &Arc<Mutex<RecordStore>>,
    mut file: Option<&mut BufWriter<File>>,
    cancellation: &CancellationScope,
    control: &mut dyn TerminalControl,
) -> Result<TelemetryCursor> {
    let mut guard =
        InlineTerminal::open(BufWriter::new(stderr()), 12).wrap_err("open inline terminal")?;
    let terminal = guard.terminal_mut().context("inline terminal is closed")?;
    let capture = TerminalCapture::current().context("terminal log capture not installed")?;
    let mut cursor = TelemetryCursor::default();
    let mut navigation = Navigation::default();
    let mut details_cache: Option<TelemetryDetailCache> = None;
    loop {
        let visibility = control.poll()?;
        if visibility == TerminalState::Exit {
            break;
        }
        let width = terminal.size()?.width;
        let (records, stats, selected_summary, detail_input) = {
            let store = store
                .lock()
                .map_err(|_poisoned| eyre::eyre!("telemetry store poisoned"))?;
            let records = cursor.take(&store);
            let stats = store.stats();
            navigation.initialize_selection(stats);
            let selected = navigation
                .selected_index(stats)
                .and_then(|index| store.iter().nth(index));
            let summary = selected.map(event_summary);
            let detail_input = if matches!(navigation.screen, Screen::Detail { .. }) {
                navigation
                    .selected
                    .and_then(|id| detail_update(&store, id, width, details_cache.as_mut()))
            } else {
                None
            };
            (records, stats, summary, detail_input)
        };
        if let (Some(id), Some((selected, related, link))) = (navigation.selected, detail_input) {
            details_cache = Some(detail_cache(
                id,
                width,
                stats,
                &selected,
                related.as_ref(),
                link,
            ));
        }
        for record in &records {
            if let Some(file) = file.as_mut() {
                write_event(file, record)?;
            }
            print_above(terminal, &event_summary(record)).wrap_err("display telemetry")?;
        }
        if !records.is_empty()
            && let Some(file) = file.as_mut()
        {
            file.flush().wrap_err("flush telemetry events file")?;
        }
        let (pending, dropped_logs) =
            capture.snapshot_limit(process_log_batch_limit(visibility))?;
        for (id, line) in &pending {
            print_above(terminal, line).wrap_err("display process log")?;
            capture.acknowledge(*id)?;
        }
        terminal.draw(|frame| {
            let text = view_text(
                &navigation,
                stats,
                details_cache.as_ref(),
                &overview(address, stats, &cursor, dropped_logs),
                selected_summary.as_deref(),
                frame.area().height,
            );
            frame.render_widget(Paragraph::new(text), frame.area());
        })?;
        if let Screen::Detail { scroll } = &mut navigation.screen
            && let Some(cache) = &details_cache
        {
            *scroll = (*scroll).min(cache.rows.len().saturating_sub(1));
        }
        if cancellation.bail_if_cancelled().is_err() {
            break;
        }
        if event::poll(Duration::from_millis(100))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
            && handle_key(&mut navigation, stats, key)
        {
            break;
        }
    }
    guard.close().wrap_err("restore inline terminal")?;
    Ok(cursor)
}

fn view_text(
    navigation: &Navigation,
    stats: StoreStats,
    cache: Option<&TelemetryDetailCache>,
    overview: &str,
    summary: Option<&str>,
    height: u16,
) -> String {
    match navigation.screen {
        Screen::Overview => format!(
            "{}\nSelected: {}\nUp/Down select · Enter inspect",
            overview,
            summary.unwrap_or("none or evicted")
        ),
        Screen::Detail { scroll } => match (navigation.selected_index(stats), cache) {
            (Some(_), Some(cache)) if Some(cache.id) == navigation.selected => {
                let start = scroll.min(cache.rows.len().saturating_sub(1));
                let height = usize::from(height.saturating_sub(2));
                format!(
                    "Event {} · row {}/{} · arrows/PgUp/PgDn · Esc back\n{}",
                    cache.id,
                    start + 1,
                    cache.rows.len(),
                    cache
                        .rows
                        .iter()
                        .skip(start)
                        .take(height)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("\n")
                )
            }
            _ => "Selected event was evicted. Press Esc to return.".into(),
        },
    }
}

fn handle_key(navigation: &mut Navigation, stats: StoreStats, key: event::KeyEvent) -> bool {
    match key.code {
        KeyCode::Char('q') => return true,
        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => return true,
        KeyCode::Esc if navigation.back() => return true,
        KeyCode::Up => navigation.previous(stats),
        KeyCode::Down => navigation.next(stats),
        KeyCode::PageUp => {
            for _ in 0..10 {
                navigation.previous(stats);
            }
        }
        KeyCode::PageDown => {
            for _ in 0..10 {
                navigation.next(stats);
            }
        }
        KeyCode::Home => {
            if let Screen::Detail { scroll } = &mut navigation.screen {
                *scroll = 0;
            }
        }
        KeyCode::End => {
            if let Screen::Detail { scroll } = &mut navigation.screen {
                *scroll = usize::MAX;
            }
        }
        KeyCode::Enter => navigation.enter_detail(stats),
        _ => {}
    }
    false
}

fn overview(
    address: SocketAddr,
    stats: StoreStats,
    cursor: &TelemetryCursor,
    dropped_logs: u64,
) -> String {
    format!(
        "OTLP logs: http://{address}/v1/logs  ·  q/Esc/Ctrl+C quit\nAccepted: {}  Retained: {}  Decisions: {}  Results: {}\nEvicted: {}  Rejected: {}  Missed before display: {}\nUpstream truncated: {}  Process logs evicted: {}\nIn-memory only unless --events-file is specified",
        stats.accepted,
        stats.records,
        cursor.decisions,
        cursor.results,
        stats.evicted,
        stats.rejected_oversize,
        cursor.missed,
        stats.upstream_truncated,
        dropped_logs
    )
}
