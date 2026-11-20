use super::app_server_turn_error::AppServerTurnError;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerCompletedTurn {
    pub(crate) id: String,
    pub(crate) status: String,
    pub(crate) error: Option<AppServerTurnError>,
}
