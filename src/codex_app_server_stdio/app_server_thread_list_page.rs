use super::AppServerThread;
use facet::Facet;

/// A single server-owned page of persisted Codex threads.
#[derive(Facet, Debug)]
pub struct AppServerThreadListPage {
    pub data: Vec<AppServerThread>,
    #[facet(rename = "nextCursor")]
    pub next_cursor: Option<String>,
}
