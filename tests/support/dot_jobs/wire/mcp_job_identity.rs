use facet::Facet;
use teamy_codex::dot_jobs::JobId;

#[derive(Facet)]
pub(crate) struct McpJobIdentity {
    pub(crate) job_id: JobId,
}
