use super::super::JobId;
use super::super::JobPrompt;
use super::super::claim_id::ClaimId;
use facet::Facet;

#[derive(Facet)]
pub(super) struct ClaimResult {
    pub job_id: JobId,
    pub claim_id: ClaimId,
    pub prompt: JobPrompt,
}
