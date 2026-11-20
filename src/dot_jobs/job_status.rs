use super::DeliveryPhase;
use super::JobId;
use super::JobPhase;
use facet::Facet;

/// Status and elapsed milliseconds for the same job. Timestamps are relative to submission.
#[derive(Clone, Copy, Debug, Eq, Facet, PartialEq)]
pub struct JobStatus {
    pub id: JobId,
    pub phase: JobPhase,
    pub delivery: DeliveryPhase,
    pub delivery_elapsed_ms: Option<u64>,
    pub claim_elapsed_ms: Option<u64>,
    pub completion_elapsed_ms: Option<u64>,
}
