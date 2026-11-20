use super::super::AppServerThreadHandle;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerThreadResponse {
    pub(crate) thread: AppServerThreadHandle,
}
