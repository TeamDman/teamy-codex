use crate::telemetry::ToolCallCorrelation;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TelemetryToolCallLink {
    pub correlation: ToolCallCorrelation,
    /// Stable sequence in the current store; absent for ambiguous/unmatched events.
    pub related: Option<u64>,
}
