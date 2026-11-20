use super::super::JobId;
use super::super::JobPhase;
use facet::Facet;

#[derive(Facet)]
pub(super) struct CompleteResult {
    pub job_id: JobId,
    pub phase: JobPhase,
}
