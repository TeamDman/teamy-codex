use facet::Facet;
use teamy_codex::dot_jobs::JobId;

#[derive(Facet)]
pub(crate) struct McpJobCompletion<'a> {
    pub(crate) job_id: &'a JobId,
    pub(crate) claim_id: &'a str,
    pub(crate) reply: &'a str,
}
