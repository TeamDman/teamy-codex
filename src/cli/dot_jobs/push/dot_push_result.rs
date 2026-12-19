use super::dot_push_batch_receipt::DotPushBatchReceipt;
use facet::Facet;

#[derive(Facet, Debug, PartialEq, Eq)]
pub(crate) struct DotPushResult {
    pub session_id: String,
    pub batches: Vec<DotPushBatchReceipt>,
}
