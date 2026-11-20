use super::McpCapabilities;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct McpInitialization {
    pub(crate) capabilities: McpCapabilities,
}
