use facet::Facet;

#[derive(Facet, Debug, Clone, PartialEq, Eq)]
pub struct UsageSnapshot {
    pub thread_id: String,
    pub cumulative_tokens: i64,
    /// Latest metadata setting, NOT attribution of `cumulative_tokens`.
    pub last_observed_model: Option<String>,
    /// Latest metadata setting, NOT historical attribution.
    pub last_observed_effort: Option<String>,
    pub archived: bool,
}
