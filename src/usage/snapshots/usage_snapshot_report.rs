use super::UsageSnapshot;
use crate::usage::UsageQuery;
use facet::Facet;

#[derive(Facet, Debug, Clone, PartialEq, Eq)]
pub struct UsageSnapshotReport {
    pub schema_version: u32,
    pub observed_at: String,
    pub source: String,
    pub scope: String,
    pub historical_attribution: String,
    pub lineage_coverage: String,
    pub query: UsageQuery,
    pub snapshots: Vec<UsageSnapshot>,
}
