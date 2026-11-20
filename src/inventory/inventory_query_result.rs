use super::InventoryRow;

#[derive(Debug)]
pub(super) struct InventoryQueryResult {
    pub(super) rows: Vec<InventoryRow>,
    pub(super) matched_count: usize,
    pub(super) truncated_count: usize,
}
