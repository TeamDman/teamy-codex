use super::ThreadSummary;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct ThreadReadResponse {
    pub(crate) thread: ThreadSummary,
}
