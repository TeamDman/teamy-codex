use super::UsageHistoryReportSource;
use super::UsageHistoryReportThreadReconciliation;
use crate::usage::records::UsageReport;
use crate::usage::records::UsageTokens;
use facet::Facet;

#[derive(Facet, Debug, Clone)]
pub struct UsageHistoryReport {
    pub schema_version: u32,
    pub observed_at: String,
    pub history_scope: String,
    pub attribution_basis: String,
    pub modern_response_records: usize,
    pub legacy_counter_delta_records: usize,
    pub duplicate_response_records_removed: usize,
    pub suppressed_legacy_records: usize,
    pub attribution_conflicts: usize,
    pub untimed_records: usize,
    pub untimed_tokens: UsageTokens,
    pub missing_threads: Vec<String>,
    pub sources: Vec<UsageHistoryReportSource>,
    pub reconciliation: Vec<UsageHistoryReportThreadReconciliation>,
    pub usage: UsageReport,
}
