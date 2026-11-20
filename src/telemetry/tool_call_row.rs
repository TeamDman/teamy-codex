use super::ToolCallCorrelation;

/// Indices refer to the original records, which remain available unmodified.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToolCallRow {
    pub decision: Option<usize>,
    pub result: Option<usize>,
    pub other: Option<usize>,
    pub correlation: ToolCallCorrelation,
}
