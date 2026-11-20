use super::McpDeliveryDestination;
use super::McpEmptyObject;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct McpEventSubscription<'a> {
    pub(crate) name: &'a str,
    pub(crate) arguments: McpEmptyObject,
    pub(crate) delivery: McpDeliveryDestination<'a>,
}
