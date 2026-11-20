use super::UsageHistoryBase;
use facet::Facet;

#[derive(Facet, Debug)]
pub(crate) struct UsageHistoryHeader {
    pub id: String,
    pub cli_version: Option<String>,
    pub history_base: Option<UsageHistoryBase>,
    pub forked_from_id: Option<String>,
    pub parent_thread_id: Option<String>,
    pub forked_from_ordinal_exclusive: Option<u64>,
    pub subagent_history_start_ordinal: Option<u64>,
}
