use super::app_server_client_info::AppServerClientInfo;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerInitializeParams<'a> {
    #[facet(rename = "clientInfo")]
    pub(crate) client_info: AppServerClientInfo<'a>,
}
