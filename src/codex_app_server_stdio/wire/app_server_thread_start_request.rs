use super::app_server_thread_start_params::AppServerThreadStartParams;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerThreadStartRequest<'a> {
    pub(crate) id: u64,
    pub(crate) method: &'a str,
    pub(crate) params: AppServerThreadStartParams<'a>,
}
