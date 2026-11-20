use super::UsageReportBucket;
use super::UsageTokens;
use crate::usage::UsageQuery;
use facet::Facet;

#[derive(Facet, Debug, Clone, PartialEq, Eq)]
pub struct UsageReport {
    pub schema_version: u32,
    pub observed_at: String,
    pub scope: String,
    pub source_provenance: String,
    pub source_coverage_claim: String,
    pub completeness: String,
    pub query: UsageQuery,
    pub records_read: usize,
    pub duplicates_removed: usize,
    pub unique_responses: usize,
    pub matched_responses: usize,
    pub unknown_model_responses: usize,
    pub unknown_effort_responses: usize,
    pub unknown_model_excluded_by_filter: usize,
    pub totals: UsageTokens,
    pub buckets: Vec<UsageReportBucket>,
}
