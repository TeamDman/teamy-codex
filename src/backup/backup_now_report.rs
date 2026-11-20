use facet::Facet;

#[derive(Facet, Debug)]
pub struct BackupNowReport {
    pub source: String,
    pub destination: String,
    pub parallel_jobs: usize,
    pub sessions_scanned: usize,
    pub active_sessions: usize,
    pub archived_sessions: usize,
    pub sessions_copied: usize,
    pub sessions_skipped: usize,
    pub global_files_scanned: usize,
    pub global_files_copied: usize,
    pub global_files_skipped: usize,
    pub bytes_copied: u64,
    pub removed_sessions_retained: usize,
    pub removed_global_files_retained: usize,
    pub manifest_path: String,
    pub completed_at: String,
}
