#[derive(Debug)]
pub(super) struct BackupSessionResult {
    pub(super) work_index: usize,
    pub(super) wrote_files: bool,
    pub(super) bytes_copied: u64,
}
