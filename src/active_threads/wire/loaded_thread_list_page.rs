use facet::Facet;

#[derive(Facet)]
pub(crate) struct LoadedThreadListPage {
    pub(crate) data: Vec<String>,
    #[facet(rename = "nextCursor")]
    pub(crate) next_cursor: Option<String>,
}
