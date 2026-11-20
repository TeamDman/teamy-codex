use super::app_server_completed_turn::AppServerCompletedTurn;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerTurnCompletedNotification {
    #[facet(rename = "threadId")]
    pub(crate) thread_id: String,
    pub(crate) turn: AppServerCompletedTurn,
}
