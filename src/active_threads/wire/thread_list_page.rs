use super::ThreadSummary;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct ThreadListPage {
    pub(crate) data: Vec<ThreadSummary>,
    #[facet(rename = "nextCursor")]
    pub(crate) next_cursor: Option<String>,
}
