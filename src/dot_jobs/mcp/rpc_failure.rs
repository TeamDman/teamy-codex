use super::rpc_error::RpcError;
use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
pub(super) struct RpcFailure<'a> {
    pub jsonrpc: &'static str,
    pub id: Option<RawJson<'a>>,
    pub error: RpcError,
}
