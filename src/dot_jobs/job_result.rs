use super::JobId;
use super::JobReply;
use facet::Facet;

/// The job's completed reply.
#[derive(Debug, Facet)]
pub struct JobResult {
    pub id: JobId,
    pub reply: JobReply,
}
