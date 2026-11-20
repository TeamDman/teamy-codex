#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HistoryStats {
    pub accepted: u64,
    pub evicted: u64,
    pub rejected: u64,
    pub records: usize,
    pub bytes: usize,
}
