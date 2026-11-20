use facet::Facet;

#[derive(Facet)]
pub(crate) struct ThreadHistoryPageParams<'a> {
    #[facet(rename = "threadId")]
    pub(crate) thread_id: &'a str,
    pub(crate) cursor: Option<&'a str>,
    pub(crate) limit: u32,
    #[facet(rename = "sortDirection")]
    pub(crate) sort_direction: &'a str,
}
