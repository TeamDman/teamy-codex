use super::McpEmptyObject;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct McpCapabilities {
    pub(crate) events: McpEmptyObject,
}
