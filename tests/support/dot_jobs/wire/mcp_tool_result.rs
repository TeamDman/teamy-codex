use facet::Facet;

#[derive(Facet)]
pub(crate) struct McpToolResult<T> {
    #[facet(rename = "isError")]
    pub(crate) is_error: Option<bool>,
    #[facet(rename = "structuredContent")]
    pub(crate) structured_content: Option<T>,
}
