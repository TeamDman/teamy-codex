use facet::Facet;

#[derive(Facet)]
pub(crate) struct McpToolArguments<'a, T> {
    pub(crate) name: &'a str,
    pub(crate) arguments: T,
}
