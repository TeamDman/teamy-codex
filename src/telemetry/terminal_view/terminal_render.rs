use super::TelemetryDetailCache;
use super::TelemetryToolCallLink;
use crate::telemetry::ShellKind;
use crate::telemetry::ToolCallCorrelation;
use crate::telemetry::command_detail;
use crate::telemetry::escape_display;
use crate::telemetry::from_telemetry_record;
use eyre::Context;
use eyre::Result;
use std::fmt::Write as _;
use std::io::Write;
use std::mem::take;
use teamy_tracing::telemetry::RecordStore;
use teamy_tracing::telemetry::StoreStats;
use teamy_tracing::telemetry::TelemetryRecord;
use teamy_tracing::telemetry::TelemetryValue;
use unicode_width::UnicodeWidthChar;

pub(super) fn event_name(record: &TelemetryRecord) -> &str {
    match record.attribute("event.name") {
        Some(TelemetryValue::String(value)) if !value.is_empty() => value,
        _ if !record.event_name.is_empty() => &record.event_name,
        _ => "unknown event",
    }
}

/// A safe one-line summary; arguments and output remain in the bounded store.
#[must_use]
pub fn event_summary(record: &TelemetryRecord) -> String {
    let name = event_name(record);
    let mut summary = name.to_owned();
    match record.attribute("tool_name") {
        Some(TelemetryValue::String(value)) if !value.is_empty() => {
            summary.push_str(" · ");
            summary.push_str(value);
        }
        _ if matches!(name, "codex.tool_decision" | "codex.tool_result") => {
            summary.push_str(" · unknown tool");
        }
        _ => {}
    }
    if event_name(record) == "codex.tool_result" {
        match record.attribute("success") {
            Some(TelemetryValue::Bool(true)) => summary.push_str(" · success"),
            Some(TelemetryValue::Bool(false)) => summary.push_str(" · failed"),
            Some(TelemetryValue::String(value)) if value == "true" => {
                summary.push_str(" · success");
            }
            Some(TelemetryValue::String(value)) if value == "false" => {
                summary.push_str(" · failed");
            }
            _ => {}
        }
        let duration = match record.attribute("duration_ms") {
            Some(TelemetryValue::Integer(value)) => u64::try_from(*value).ok(),
            Some(TelemetryValue::String(value)) => value.parse::<u64>().ok(),
            _ => None,
        };
        if let Some(duration) = duration {
            let _ = write!(summary, " · {duration} ms");
        }
    } else if event_name(record) == "codex.tool_decision"
        && let Some(TelemetryValue::String(decision)) = record.attribute("decision")
    {
        summary.push_str(" · ");
        summary.push_str(decision);
    }
    let truncated = if matches!(
        record.attribute("output_truncated"),
        Some(TelemetryValue::Bool(true))
    ) || matches!(record.attribute("output_truncated"), Some(TelemetryValue::String(value)) if value == "true")
    {
        " · output truncated"
    } else {
        ""
    };
    summary.push_str(truncated);
    single_line(&summary)
}

/// Serialize an admitted record to a caller-owned NDJSON sink.
///
/// # Errors
/// Returns an error if serialization or writing fails.
pub fn write_event(mut writer: impl Write, record: &TelemetryRecord) -> Result<()> {
    let json = facet_json::to_string(record)
        .map_err(|error| eyre::eyre!("serialize telemetry record: {error}"))?;
    writeln!(writer, "{json}").wrap_err("write telemetry event")?;
    Ok(())
}

fn single_line(input: &str) -> String {
    escape_display(input)
        .replace('\n', " ⏎ ")
        .replace('\t', " ")
}

fn attribute_text<'a>(record: &'a TelemetryRecord, key: &str) -> Option<&'a str> {
    match record.attribute(key) {
        Some(TelemetryValue::String(value)) if !value.is_empty() => Some(value),
        _ => None,
    }
}

fn source(record: &TelemetryRecord) -> Option<&str> {
    let attribute = record
        .resource_attributes
        .iter()
        .find(|attribute| attribute.key == "service.instance.id")?;
    match &attribute.value {
        TelemetryValue::String(value) if !value.is_empty() => Some(value),
        _ => None,
    }
}

/// Relate only uniquely matching retained decisions/results; never infer missing IDs.
#[must_use]
pub fn tool_link(store: &RecordStore, selected: usize) -> Option<TelemetryToolCallLink> {
    let selected_record = store.iter().nth(selected)?;
    let selected_name = event_name(selected_record);
    if !matches!(selected_name, "codex.tool_decision" | "codex.tool_result") {
        return None;
    }
    let (Some(session), Some(call)) = (
        attribute_text(selected_record, "conversation.id"),
        attribute_text(selected_record, "call_id"),
    ) else {
        return Some(TelemetryToolCallLink {
            correlation: ToolCallCorrelation::MissingIdentity,
            related: None,
        });
    };
    let selected_source = source(selected_record);
    let mut decisions = 0usize;
    let mut results = 0usize;
    let mut related = None;
    let first = store
        .stats()
        .accepted
        .saturating_sub(store.stats().records as u64)
        .saturating_add(1);
    for (index, candidate) in store.iter().enumerate() {
        if source(candidate) != selected_source
            || attribute_text(candidate, "conversation.id") != Some(session)
            || attribute_text(candidate, "call_id") != Some(call)
        {
            continue;
        }
        match event_name(candidate) {
            "codex.tool_decision" => decisions += 1,
            "codex.tool_result" => results += 1,
            _ => continue,
        }
        if index != selected && event_name(candidate) != selected_name {
            related = Some(first.saturating_add(index as u64));
        }
    }
    let correlation = if decisions > 1 || results > 1 {
        ToolCallCorrelation::Ambiguous
    } else if decisions == 1 && results == 1 {
        if selected_source.is_some() {
            ToolCallCorrelation::Exact
        } else {
            ToolCallCorrelation::SourceUnknown
        }
    } else {
        ToolCallCorrelation::Unmatched
    };
    Some(TelemetryToolCallLink {
        correlation,
        related: matches!(
            correlation,
            ToolCallCorrelation::Exact | ToolCallCorrelation::SourceUnknown
        )
        .then_some(related)
        .flatten(),
    })
}

/// Compute changed detail input while the caller has access to the store.
#[must_use]
pub fn detail_update(
    store: &RecordStore,
    id: u64,
    width: u16,
    cache: Option<&mut TelemetryDetailCache>,
) -> Option<(
    TelemetryRecord,
    Option<TelemetryRecord>,
    Option<TelemetryToolCallLink>,
)> {
    let stats = store.stats();
    let first = stats
        .accepted
        .saturating_sub(stats.records as u64)
        .saturating_add(1);
    let index = usize::try_from(id.checked_sub(first)?).ok()?;
    let selected = store.iter().nth(index)?;
    if let Some(cache) = cache {
        if cache.id == id
            && cache.width == width
            && cache.version == stats.accepted
            && cache.records == stats.records
        {
            return None;
        }
        let link = tool_link(store, index);
        if cache.id == id && cache.width == width && cache.link == link {
            cache.version = stats.accepted;
            cache.records = stats.records;
            return None;
        }
        let related = link
            .and_then(|link| link.related)
            .and_then(|seq| usize::try_from(seq.checked_sub(first)?).ok())
            .and_then(|i| store.iter().nth(i))
            .cloned();
        return Some((selected.clone(), related, link));
    }
    let link = tool_link(store, index);
    let related = link
        .and_then(|link| link.related)
        .and_then(|seq| usize::try_from(seq.checked_sub(first)?).ok())
        .and_then(|i| store.iter().nth(i))
        .cloned();
    Some((selected.clone(), related, link))
}

#[must_use]
pub fn detail_cache(
    id: u64,
    width: u16,
    stats: StoreStats,
    selected: &TelemetryRecord,
    related: Option<&TelemetryRecord>,
    link: Option<TelemetryToolCallLink>,
) -> TelemetryDetailCache {
    let mut text = String::new();
    if let Some(link) = link {
        let label = match link.correlation {
            ToolCallCorrelation::Exact => "matched by source, session and call ID",
            ToolCallCorrelation::SourceUnknown => {
                "matched by session and call ID; producer source unknown"
            }
            ToolCallCorrelation::MissingIdentity => "unmatched: missing session or call ID",
            ToolCallCorrelation::Ambiguous => "ambiguous: duplicate decisions or results",
            ToolCallCorrelation::Unmatched => "unmatched in retained history",
            ToolCallCorrelation::OtherEvent => "not a tool event",
        };
        let _ = writeln!(text, "Correlation: {label}\n");
    }
    text.push_str("Selected event:\n");
    text.push_str(&detail_text(selected));
    if let Some(record) = related {
        let _ = write!(text, "\n\nRelated {}:\n", single_line(event_name(record)));
        text.push_str(&detail_text(record));
    }
    TelemetryDetailCache {
        id,
        width,
        version: stats.accepted,
        records: stats.records,
        link,
        rows: detail_rows(&text, width),
    }
}

/// Preserve the complete record while showing arguments and output as readable text.
#[must_use]
pub fn detail_text(record: &TelemetryRecord) -> String {
    let mut text = String::new();
    let detail = command_detail(&from_telemetry_record(record));
    if let Some(command) = &detail.command {
        text.push_str("Command:\n");
        text.push_str(&escape_display(command));
        text.push_str("\n\nShell: ");
        match &detail.shell {
            ShellKind::PowerShell(shell) => {
                text.push_str("PowerShell (");
                text.push_str(&escape_display(shell));
                text.push(')');
            }
            ShellKind::Other(shell) => text.push_str(&escape_display(shell)),
            ShellKind::Unknown => text.push_str("unknown or implicit"),
        }
        if let Some(workdir) = &detail.workdir {
            text.push_str("\nWorking directory: ");
            text.push_str(&escape_display(workdir));
        }
        text.push_str("\n\n");
    }
    if detail.output_truncated == Some(true) {
        text.push_str("Sender reports output was truncated.\n\n");
    }
    for (key, title) in [("arguments", "Arguments"), ("output", "Output preview")] {
        if let Some(TelemetryValue::String(value)) = record.attribute(key) {
            text.push_str(title);
            text.push_str(":\n");
            text.push_str(&escape_display(value));
            text.push_str("\n\n");
        }
    }
    text.push_str("Complete record (including unknown fields):\n");
    text.push_str(&escape_display(&format!("{record:#?}")));
    text
}

/// Wrap without dropping any characters; navigation uses logical rows rather than u16 offsets.
#[must_use]
pub fn detail_rows(text: &str, width: u16) -> Vec<String> {
    let width = usize::from(width.max(1));
    let text = text.replace('\t', "\\t");
    let mut rows = Vec::new();
    let mut line = String::new();
    let mut used = 0usize;
    for ch in text.chars() {
        if ch == '\n' {
            rows.push(take(&mut line));
            used = 0;
            continue;
        }
        let cells = ch.width().unwrap_or(0);
        if used > 0 && used.saturating_add(cells) > width {
            rows.push(take(&mut line));
            used = 0;
        }
        line.push(ch);
        used = used.saturating_add(cells);
    }
    rows.push(line);
    rows
}
