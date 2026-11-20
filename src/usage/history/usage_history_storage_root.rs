use std::path::PathBuf;

pub(super) struct UsageHistoryStorageRoot {
    pub id: String,
    pub path: PathBuf,
    pub counter: i64,
}
