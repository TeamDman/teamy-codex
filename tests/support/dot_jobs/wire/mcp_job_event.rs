use super::McpJobIdentity;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct McpJobEvent {
    #[facet(rename = "eventId")]
    pub(crate) event_id: String,
    pub(crate) name: String,
    pub(crate) data: McpJobIdentity,
}
