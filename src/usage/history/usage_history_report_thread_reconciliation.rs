use facet::Facet;

#[derive(Facet, Debug, Clone)]
pub struct UsageHistoryReportThreadReconciliation {
    pub thread_id: String,
    pub database_counter_at_query_start: i64,
    pub latest_log_counter: Option<i64>,
    pub recorded_response_tokens: i64,
    /// Signed difference, never silently adjusted to match the database.
    pub database_minus_recorded: i64,
}
