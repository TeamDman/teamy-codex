use super::app_server_turn_start_params::AppServerTurnStartParams;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerTurnStartRequest<'a> {
    pub(crate) id: u64,
    pub(crate) method: &'a str,
    pub(crate) params: AppServerTurnStartParams<'a>,
}
