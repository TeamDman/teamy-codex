use facet::Facet;
use std::collections::BTreeMap;

#[derive(Facet)]
pub(super) struct RpcError {
    pub code: i32,
    pub message: &'static str,
    #[facet(skip_serializing_if = Option::is_none)]
    pub data: Option<BTreeMap<&'static str, &'static str>>,
}
