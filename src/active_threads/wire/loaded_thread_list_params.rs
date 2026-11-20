use facet::Facet;

#[derive(Facet)]
pub(crate) struct LoadedThreadListParams<'a> {
    pub(crate) limit: u32,
    pub(crate) cursor: Option<&'a str>,
}
