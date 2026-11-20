use facet::Facet;

#[derive(Facet)]
pub(crate) struct McpRpcRequest<'a, T> {
    pub(crate) jsonrpc: &'a str,
    pub(crate) id: u64,
    pub(crate) method: &'a str,
    pub(crate) params: T,
}
