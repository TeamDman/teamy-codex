use super::AppServerTurnFinalStatus;
use facet::Facet;

/// Bounded, typed result of one Codex turn.
#[derive(Facet, Debug)]
pub struct AppServerTurnOutcome {
    pub thread_id: String,
    pub turn_id: String,
    pub status: AppServerTurnFinalStatus,
    pub error_message: Option<String>,
    pub final_message: Option<String>,
    pub events_seen: u32,
    pub requests_declined: u32,
}
