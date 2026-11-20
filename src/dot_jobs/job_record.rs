use super::{DeliveryPhase, JobId, JobPhase, JobStatus};
use std::time::Instant;
use uuid::Uuid;

pub(super) struct JobRecord {
    pub status: JobStatus,
    pub claim: Option<Uuid>,
    pub prompt: String,
    pub reply: Option<String>,
    submitted_at: Instant,
}

impl JobRecord {
    pub fn new(id: JobId, prompt: String) -> Self {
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
            prompt,
            reply: None,
            submitted_at: Instant::now(),
        }
    }

    pub fn elapsed_ms(&self) -> u64 {
        u64::try_from(self.submitted_at.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}
