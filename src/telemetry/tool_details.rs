use super::CodexEvent;
use super::CodexEventFieldValue;
use super::CodexToolDecision;
use super::CodexToolResult;
use super::command_detail;

fn text(event: &CodexEvent, key: &str) -> Option<String> {
    match event.field(key) {
        Some(CodexEventFieldValue::Text(value)) => Some(value.clone()),
        _ => None,
    }
}

/// Decode a decision only for the matching event name.
#[must_use]
pub fn tool_decision(event: &CodexEvent) -> Option<CodexToolDecision> {
    (event.name == "codex.tool_decision").then(|| CodexToolDecision {
        tool_name: text(event, "tool_name"),
        decision: text(event, "decision"),
        decision_source: text(event, "source"),
    })
}

/// Decode release-style string values as well as typed OTLP values.
#[must_use]
pub fn tool_result(event: &CodexEvent) -> Option<CodexToolResult> {
    if event.name != "codex.tool_result" {
        return None;
    }
    let success = match event.field("success") {
        Some(CodexEventFieldValue::Bool(value)) => Some(*value),
        Some(CodexEventFieldValue::Text(value)) if value == "true" => Some(true),
        Some(CodexEventFieldValue::Text(value)) if value == "false" => Some(false),
        _ => None,
    };
    let duration_ms = match event.field("duration_ms") {
        Some(CodexEventFieldValue::Integer(value)) => u64::try_from(*value).ok(),
        Some(CodexEventFieldValue::Text(value)) => value.parse().ok(),
        _ => None,
    };
    Some(CodexToolResult {
        tool_name: text(event, "tool_name"),
        success,
        duration_ms,
        detail: command_detail(event),
    })
}
