use super::empty::Empty;
use facet::Facet;

#[derive(Facet)]
pub(super) struct McpCapabilities {
    pub tools: Empty,
    pub events: Empty,
}
