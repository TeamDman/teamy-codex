use super::McpEventDefinition;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct McpEventCatalog {
    pub(crate) events: Vec<McpEventDefinition>,
}
