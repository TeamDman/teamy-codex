use facet::Facet;

/// Terminal status from the authoritative `turn/completed` event.
#[derive(Facet, Clone, Copy, Debug, Eq, PartialEq)]
#[facet(rename_all = "camelCase")]
#[repr(u8)]
pub enum AppServerTurnFinalStatus {
    Completed,
    Interrupted,
    Failed,
}
