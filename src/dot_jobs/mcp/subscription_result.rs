use facet::Facet;

#[derive(Facet)]
#[facet(rename_all = "camelCase")]
pub(super) struct SubscriptionResult {
    pub id: String,
    pub refresh_before: String,
    pub cursor: Option<String>,
    pub truncated: bool,
}
