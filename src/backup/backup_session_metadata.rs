use super::BackupFileSignature;
use facet::Facet;

#[derive(Facet, Debug)]
pub(super) struct BackupSessionMetadata {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) cwd: String,
    pub(super) created_at_ms: Option<i64>,
    pub(super) updated_at_ms: Option<i64>,
    pub(super) recency_at_ms: i64,
    pub(super) archived: bool,
    pub(super) tokens_used: i64,
    pub(super) source: String,
    pub(super) thread_source: Option<String>,
    pub(super) model: Option<String>,
    pub(super) reasoning_effort: Option<String>,
    pub(super) rollout_file: Option<String>,
    pub(super) rollout_source_signature: Option<BackupFileSignature>,
}
