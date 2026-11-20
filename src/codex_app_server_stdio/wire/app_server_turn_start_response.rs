use super::app_server_turn_head::AppServerTurnHead;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerTurnStartResponse {
    pub(crate) turn: AppServerTurnHead,
}
