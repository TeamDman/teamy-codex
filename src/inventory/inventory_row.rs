use facet::Facet;

#[derive(Clone, Facet, Debug, Eq, PartialEq)]
pub struct InventoryRow {
    pub task_id: String,
    pub title: String,
    pub cwd: String,
    pub last_activity_ms: i64,
    pub last_activity_source: String,
    pub archived: bool,
    pub pinned: bool,
    pub agent_role: Option<String>,
    pub agent_path: Option<String>,
    pub agent_name: Option<String>,
    pub model: Option<String>,
    pub reasoning_effort: Option<String>,
    pub tokens_used: Option<i64>,
    pub source: Option<String>,
    pub thread_source: Option<String>,
}
