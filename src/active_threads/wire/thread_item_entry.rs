use super::ThreadItem;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct ThreadItemEntry {
    pub(crate) item: ThreadItem,
    #[facet(rename = "startedAtMs")]
    pub(crate) started_at_ms: Option<i64>,
}
