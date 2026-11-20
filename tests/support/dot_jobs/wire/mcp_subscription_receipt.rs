use facet::Facet;

#[derive(Facet)]
pub(crate) struct McpSubscriptionReceipt {
    pub(crate) id: String,
    #[facet(rename = "refreshBefore")]
    pub(crate) refresh_before: String,
}
