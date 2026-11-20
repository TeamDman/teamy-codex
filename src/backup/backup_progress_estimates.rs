use std::time::Duration;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct BackupProgressEstimates {
    pub(super) bytes_remaining: u64,
    pub(super) bytes_per_second: Option<u64>,
    pub(super) average_time_per_item: Option<Duration>,
    pub(super) eta_from_items: Option<Duration>,
    pub(super) eta_from_bytes: Option<Duration>,
}
