#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct BackupWorkTotals {
    pub(super) items: usize,
    pub(super) bytes: u64,
}
