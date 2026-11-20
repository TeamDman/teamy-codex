use super::app_server_elicitation_denied_result::AppServerElicitationDeniedResult;
use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
pub(crate) struct AppServerRpcElicitationDeniedResponse<'a> {
    pub(crate) id: RawJson<'a>,
    pub(crate) result: AppServerElicitationDeniedResult<'a>,
}
