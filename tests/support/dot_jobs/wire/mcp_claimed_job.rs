use facet::Facet;
use teamy_codex::dot_jobs::JobId;

#[derive(Facet)]
pub(crate) struct McpClaimedJob {
    pub(crate) job_id: JobId,
    pub(crate) prompt: String,
    pub(crate) claim_id: String,
}
