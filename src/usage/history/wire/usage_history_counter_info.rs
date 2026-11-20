use crate::usage::records::UsageTokens;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct UsageHistoryCounterInfo {
    pub total_token_usage: UsageTokens,
    pub last_token_usage: UsageTokens,
}
