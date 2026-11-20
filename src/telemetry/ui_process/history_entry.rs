#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HistoryEntry {
    pub sequence: u64,
    pub payload: Vec<u8>,
}
