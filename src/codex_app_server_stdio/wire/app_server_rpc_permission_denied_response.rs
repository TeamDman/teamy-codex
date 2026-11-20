use super::app_server_permission_denied_result::AppServerPermissionDeniedResult;
use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
pub(crate) struct AppServerRpcPermissionDeniedResponse<'a> {
    pub(crate) id: RawJson<'a>,
    pub(crate) result: AppServerPermissionDeniedResult,
}
