use super::app_server_completed_item::AppServerCompletedItem;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerItemCompletedNotification {
    #[facet(rename = "threadId")]
    pub(crate) thread_id: String,
    #[facet(rename = "turnId")]
    pub(crate) turn_id: String,
    pub(crate) item: AppServerCompletedItem,
}
