use super::UsageRecord;
use facet::Facet;

/// Version 1 explicitly carries response deltas, never cumulative snapshots.
/// coverage and provenance describe the supplier's claims, not verified completeness.
#[derive(Facet, Debug, Clone, PartialEq, Eq)]
pub struct UsageExport {
    pub schema_version: u32,
    pub accounting: String,
    pub provenance: String,
    pub coverage: String,
    pub records: Vec<UsageRecord>,
}
