use super::ThreadRuntimeStatus;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct ThreadSummary {
    pub(crate) id: String,
    pub(crate) name: Option<String>,
    pub(crate) status: Option<ThreadRuntimeStatus>,
    #[facet(rename = "createdAt")]
    pub(crate) created_at: Option<i64>,
    #[facet(rename = "updatedAt")]
    pub(crate) updated_at: Option<i64>,
    #[facet(rename = "recencyAt")]
    pub(crate) recency_at: Option<i64>,
}
