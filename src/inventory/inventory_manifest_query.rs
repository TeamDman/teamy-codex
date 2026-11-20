use super::InventoryManifestCwdFilter;
use facet::Facet;

#[derive(Facet, Debug)]
pub(super) struct InventoryManifestQuery {
    pub(super) active_since: String,
    pub(super) active_since_source: String,
    pub(super) active_since_duration_ms: i64,
    pub(super) cutoff_ms: i64,
    pub(super) cutoff_source: String,
    pub(super) cutoff_inclusive: bool,
    pub(super) cwd_under: Vec<InventoryManifestCwdFilter>,
    pub(super) cwd_under_semantics: String,
    pub(super) include_archived: bool,
    pub(super) include_archived_source: String,
    pub(super) limit: Option<u64>,
    pub(super) limit_source: String,
    pub(super) last_activity_semantics: String,
    pub(super) ordering: String,
}
