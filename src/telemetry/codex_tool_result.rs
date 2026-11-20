use super::CommandDetail;

/// Known result fields; missing and invalid values remain unknown.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CodexToolResult {
    pub tool_name: Option<String>,
    pub success: Option<bool>,
    pub duration_ms: Option<u64>,
    pub detail: CommandDetail,
}
