use super::app_server_thread_list_params::AppServerThreadListParams;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerThreadListRequest<'a> {
    pub(crate) id: u64,
    pub(crate) method: &'a str,
    pub(crate) params: AppServerThreadListParams<'a>,
}
