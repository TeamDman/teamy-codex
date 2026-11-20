//! Codex-specific presentation data. This module does not receive telemetry.
mod codex_event;
mod codex_event_field;
mod codex_event_field_value;
mod codex_tool_decision;
mod codex_tool_result;
mod command_detail;
mod command_detail_shell_kind;
mod correlate;
mod detail;
mod exec_command_arguments;
#[cfg(feature = "telemetry")]
mod otlp_adapter;
#[cfg(feature = "telemetry")]
pub mod terminal_capture;
#[cfg(feature = "telemetry")]
mod terminal_foundation;
#[cfg(feature = "telemetry")]
pub mod terminal_navigation;
#[cfg(feature = "telemetry")]
pub mod terminal_view;
mod tool_call_correlation;
mod tool_call_row;
mod tool_details;
#[cfg(all(windows, feature = "windows-tray"))]
pub mod tray_app;
#[cfg(all(windows, feature = "windows-tray"))]
pub mod tray_child;
#[cfg(all(windows, feature = "windows-tray"))]
pub mod tray_owner;
#[cfg(all(windows, feature = "windows-tray"))]
mod tray_visibility;
#[cfg(all(windows, feature = "windows-tray"))]
pub mod ui_process;
#[cfg(all(windows, feature = "windows-tray"))]
pub mod windows_foundation;

pub use codex_event::CodexEvent;
pub use codex_event_field::CodexEventField;
pub use codex_event_field::CodexEventField as Field;
pub use codex_event_field_value::CodexEventFieldValue;
pub use codex_event_field_value::CodexEventFieldValue as FieldValue;
pub use codex_tool_decision::CodexToolDecision;
pub use codex_tool_decision::CodexToolDecision as ToolDecision;
pub use codex_tool_result::CodexToolResult;
pub use codex_tool_result::CodexToolResult as ToolResult;
pub use command_detail::CommandDetail;
pub use command_detail_shell_kind::CommandDetailShellKind;
pub use command_detail_shell_kind::CommandDetailShellKind as ShellKind;
pub use correlate::correlate;
pub use detail::command_detail;
pub use detail::escape_display;
use exec_command_arguments::ExecCommandArguments;
#[cfg(feature = "telemetry")]
pub use otlp_adapter::from_telemetry_record;
pub use tool_call_correlation::ToolCallCorrelation;
pub use tool_call_correlation::ToolCallCorrelation as Correlation;
pub use tool_call_row::ToolCallRow;
pub use tool_details::tool_decision;
pub use tool_details::tool_result;
