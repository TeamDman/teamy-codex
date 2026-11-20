use super::super::JobId;
use super::super::JobReply;
use super::super::claim_id::ClaimId;
use facet::Facet;

#[derive(Facet)]
pub(super) struct CompleteParams {
    pub job_id: JobId,
    pub claim_id: ClaimId,
    pub reply: JobReply,
}
