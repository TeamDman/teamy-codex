use super::app_server_turn_interrupt_params::AppServerTurnInterruptParams;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerTurnInterruptRequest<'a> {
    pub(crate) id: u64,
    pub(crate) method: &'a str,
    pub(crate) params: AppServerTurnInterruptParams<'a>,
}
