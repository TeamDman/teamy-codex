use super::UsageHistoryCounterInfo;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct UsageHistoryCounterEvent {
    #[facet(rename = "type")]
    pub kind: String,
    pub info: Option<UsageHistoryCounterInfo>,
}
