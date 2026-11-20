use facet::Facet;
use serde::{Deserialize, Serialize};

/// The webhook's delivery state, independent of the connector's work.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Facet, PartialEq, Serialize)]
#[repr(u8)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryPhase {
    Pending,
    Accepted,
    Failed,
}
