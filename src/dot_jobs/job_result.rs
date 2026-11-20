use super::JobId;
use facet::Facet;
use serde::{Deserialize, Serialize};
use std::fmt::{self, Debug, Formatter};

/// The job's completed reply. Debug formatting omits its body.
#[expect(
    clippy::unsafe_derive_deserialize,
    reason = "The generated Facet implementation uses unsafe internally, and deserialization validates the wire fields"
)]
#[derive(Deserialize, Facet, Serialize)]
pub struct JobResult {
    pub id: JobId,
    pub reply: String,
}

impl Debug for JobResult {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("JobResult")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}
