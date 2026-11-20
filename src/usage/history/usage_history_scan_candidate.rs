use crate::usage::records::UsageRecord;

pub(super) struct UsageHistoryScanCandidate {
    pub record: UsageRecord,
    pub turn: Option<String>,
    pub modern: bool,
}
