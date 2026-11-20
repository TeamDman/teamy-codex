use super::app_server_empty_params::AppServerEmptyParams;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerInitializedNotification<'a> {
    pub(crate) method: &'a str,
    pub(crate) params: AppServerEmptyParams,
}
