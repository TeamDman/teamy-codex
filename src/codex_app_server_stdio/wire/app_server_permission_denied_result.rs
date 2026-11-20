use super::app_server_empty_params::AppServerEmptyParams;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerPermissionDeniedResult {
    pub(crate) permissions: AppServerEmptyParams,
}
