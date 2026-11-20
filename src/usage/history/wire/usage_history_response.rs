use crate::usage::records::UsageTokens;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct UsageHistoryResponse {
    pub thread_id: String,
    pub turn_id: Option<String>,
    pub response_id: String,
    pub usage: Option<UsageTokens>,
    pub effective_model: Option<String>,
    pub effective_effort: Option<String>,
}
