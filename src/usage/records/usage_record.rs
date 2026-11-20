use super::UsageTokens;
use facet::Facet;

/// One discrete response, attributed to its originating thread.
/// Null model/effort means unavailable, never inferred from current settings.
#[derive(Facet, Debug, Clone, PartialEq, Eq)]
pub struct UsageRecord {
    pub response_id: String,
    pub thread_id: String,
    /// Completion timestamp, RFC3339 with an explicit offset.
    pub completed_at: String,
    pub effective_model: Option<String>,
    pub effective_effort: Option<String>,
    pub tokens: UsageTokens,
}
