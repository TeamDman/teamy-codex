use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
pub(super) struct RpcRequest<'a> {
    pub jsonrpc: &'a str,
    pub id: Option<RawJson<'a>>,
    pub method: &'a str,
    pub params: Option<RawJson<'a>>,
}
