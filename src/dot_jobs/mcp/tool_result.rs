use super::tool_text::ToolText;
use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
#[facet(rename_all = "camelCase")]
pub(super) struct ToolResult {
    pub content: [ToolText; 1],
    #[facet(skip_serializing_if = Option::is_none)]
    pub structured_content: Option<RawJson<'static>>,
    pub is_error: bool,
}
