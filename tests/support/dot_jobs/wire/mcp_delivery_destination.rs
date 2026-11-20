use facet::Facet;

#[derive(Facet)]
pub(crate) struct McpDeliveryDestination<'a> {
    pub(crate) mode: &'a str,
    pub(crate) url: &'a str,
    #[facet(skip_serializing_if = Option::is_none)]
    pub(crate) secret: Option<String>,
}
