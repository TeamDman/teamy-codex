use super::{DeliveryPhase, JobId, JobPhase};
use facet::Facet;
use serde::{Deserialize, Serialize};

/// Status and elapsed milliseconds for the same job. Timestamps are relative to submission.
#[expect(
    clippy::unsafe_derive_deserialize,
    reason = "The generated Facet implementation uses unsafe internally, and deserialization validates the wire fields"
)]
#[derive(Clone, Copy, Debug, Deserialize, Eq, Facet, PartialEq, Serialize)]
pub struct JobStatus {
    pub id: JobId,
    pub phase: JobPhase,
    pub delivery: DeliveryPhase,
    pub delivery_elapsed_ms: Option<u64>,
    pub claim_elapsed_ms: Option<u64>,
    pub completion_elapsed_ms: Option<u64>,
}
