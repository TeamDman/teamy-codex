use super::InventoryCwdFilter;

#[derive(Debug)]
pub(super) struct InventoryQuery<'a> {
    pub(super) cutoff_ms: i64,
    pub(super) cwd_under: &'a [InventoryCwdFilter],
    pub(super) include_archived: bool,
    pub(super) limit: Option<usize>,
}
