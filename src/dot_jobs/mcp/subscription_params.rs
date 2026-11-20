use super::empty::Empty;
use super::subscription_delivery::SubscriptionDelivery;
use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
#[facet(rename_all = "camelCase")]
pub(super) struct SubscriptionParams<'a> {
    pub name: &'a str,
    // The Empty shape rejects unknown subscription filters during decoding.
    #[facet(rename = "arguments")]
    _arguments: Option<Empty>,
    pub delivery: SubscriptionDelivery<'a>,
    pub cursor: Option<RawJson<'a>>,
    pub ttl_ms: Option<i64>,
}
