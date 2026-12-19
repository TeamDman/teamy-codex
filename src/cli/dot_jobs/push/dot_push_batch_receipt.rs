use facet::Facet;
use teamy_dot_bridge_protocol::ExcerptState;

#[derive(Facet, Debug, PartialEq, Eq)]
pub(crate) struct DotPushBatchReceipt {
    pub batch_id: String,
    pub sequence: u32,
    pub state: ExcerptState,
}
