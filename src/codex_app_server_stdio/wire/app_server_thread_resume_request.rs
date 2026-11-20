use super::app_server_thread_resume_params::AppServerThreadResumeParams;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerThreadResumeRequest<'a> {
    pub(crate) id: u64,
    pub(crate) method: &'a str,
    pub(crate) params: AppServerThreadResumeParams<'a>,
}
