use super::job_reference::JobReference;
use facet::Facet;

#[derive(Facet)]
#[facet(rename_all = "camelCase")]
pub(crate) struct JobEvent {
    pub event_id: String,
    pub name: &'static str,
    pub timestamp: String,
    pub data: JobReference,
    pub cursor: Option<String>,
}
