use super::app_server_initialize_params::AppServerInitializeParams;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerInitializeRequest<'a> {
    pub(crate) id: u64,
    pub(crate) method: &'a str,
    pub(crate) params: AppServerInitializeParams<'a>,
}
