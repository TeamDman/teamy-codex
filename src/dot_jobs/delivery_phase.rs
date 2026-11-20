use facet::Facet;

/// The webhook's delivery state, independent of the connector's work.
#[derive(Clone, Copy, Debug, Eq, Facet, PartialEq)]
#[repr(u8)]
#[facet(rename_all = "snake_case")]
pub enum DeliveryPhase {
    Pending,
    Accepted,
    Failed,
}
