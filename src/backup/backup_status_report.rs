use facet::Facet;

#[derive(Facet, Debug)]
pub struct BackupStatusReport {
    pub source: String,
    pub destination: String,
    pub config_path: String,
    pub manifest_path: String,
    pub destination_exists: bool,
    pub manifest_exists: bool,
    pub manifest_source_matches: bool,
    pub last_backup_at: Option<String>,
    pub source_sessions: usize,
    pub active_sessions: usize,
    pub archived_sessions: usize,
    pub tracked_sessions: usize,
    pub pending_sessions: usize,
    pub pending_session_bytes: u64,
    pub source_global_files: usize,
    pub tracked_global_files: usize,
    pub pending_global_files: usize,
    pub pending_global_bytes: u64,
    pub removed_sessions_retained: usize,
    pub removed_global_files_retained: usize,
}
