use super::DeliveryPhase;
use super::JobId;
use super::JobPhase;
use super::JobPrompt;
use super::JobReply;
use super::JobStatus;
use super::claim_id::ClaimId;
use std::time::Instant;

pub(super) struct JobRecord {
    pub status: JobStatus,
    pub claim: Option<ClaimId>,
    pub prompt: Option<JobPrompt>,
    pub reply: Option<JobReply>,
    submitted_at: Instant,
}

impl JobRecord {
    pub fn new(id: JobId, prompt: JobPrompt) -> Self {
        Self {
            status: JobStatus {
                id,
                phase: JobPhase::Queued,
                delivery: DeliveryPhase::Pending,
                delivery_elapsed_ms: None,
                claim_elapsed_ms: None,
                completion_elapsed_ms: None,
            },
            claim: None,
            prompt: Some(prompt),
            reply: None,
            submitted_at: Instant::now(),
        }
    }

    pub fn elapsed_ms(&self) -> u64 {
        u64::try_from(self.submitted_at.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}
