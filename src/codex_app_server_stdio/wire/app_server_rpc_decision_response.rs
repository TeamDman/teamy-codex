use super::app_server_decision_result::AppServerDecisionResult;
use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
pub(crate) struct AppServerRpcDecisionResponse<'a> {
    pub(crate) id: RawJson<'a>,
    pub(crate) result: AppServerDecisionResult<'a>,
}
