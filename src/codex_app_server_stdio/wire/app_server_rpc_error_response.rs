use super::app_server_rpc_error::AppServerRpcError;
use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
pub(crate) struct AppServerRpcErrorResponse<'a> {
    pub(crate) id: RawJson<'a>,
    pub(crate) error: AppServerRpcError<'a>,
}
