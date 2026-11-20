use super::super::JobId;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct JobReference {
    pub job_id: JobId,
}
