use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub(super) struct BackupProgressState {
    pub(super) started_items: usize,
    pub(super) completed_items: usize,
    pub(super) completed_bytes: u64,
    pub(super) in_flight_bytes: BTreeMap<usize, u64>,
}
