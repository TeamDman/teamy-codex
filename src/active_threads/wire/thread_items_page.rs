use super::ThreadItemEntry;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct ThreadItemsPage {
    pub(crate) data: Vec<ThreadItemEntry>,
    #[facet(rename = "nextCursor")]
    pub(crate) next_cursor: Option<String>,
}
