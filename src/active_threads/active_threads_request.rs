use super::ActiveThreadsArchiveFilter;

#[derive(Debug)]
pub struct ActiveThreadsRequest {
    pub active_only: bool,
    pub limit: Option<usize>,
    pub isolated: bool,
    pub archive_filter: ActiveThreadsArchiveFilter,
}
