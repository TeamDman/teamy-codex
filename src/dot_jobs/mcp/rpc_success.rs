use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
pub(super) struct RpcSuccess<'a, T> {
    pub jsonrpc: &'static str,
    pub id: RawJson<'a>,
    pub result: T,
}
