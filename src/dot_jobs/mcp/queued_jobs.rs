use super::job_reference::JobReference;
use facet::Facet;

#[derive(Facet)]
pub(super) struct QueuedJobs {
    pub jobs: Vec<JobReference>,
}
