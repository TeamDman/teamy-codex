use facet::Facet;
use serde::{Deserialize, Serialize};

/// The connector's progress through a job.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Facet, PartialEq, Serialize)]
#[repr(u8)]
#[serde(rename_all = "snake_case")]
pub enum JobPhase {
    Queued,
    Claimed,
    Completed,
}
