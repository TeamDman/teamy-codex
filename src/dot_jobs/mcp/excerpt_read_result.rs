use super::super::JobId;
use super::super::JobPrompt;
use facet::Facet;

#[derive(Facet)]
pub(super) struct ExcerptReadResult {
    pub(super) job_id: JobId,
    pub(super) session_id: JobId,
    pub(super) sequence: u32,
    pub(super) text: JobPrompt,
}
