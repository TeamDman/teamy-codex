use facet::Facet;

#[derive(Facet)]
pub(crate) struct McpRpcResponse<T> {
    pub(crate) result: T,
}
