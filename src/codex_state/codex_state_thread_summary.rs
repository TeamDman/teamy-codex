use facet::Facet;

#[derive(Facet, Debug)]
pub struct CodexStateThreadSummary {
    pub id: String,
    pub title: String,
    pub cwd: String,
    pub created_at_ms: Option<i64>,
    pub updated_at_ms: Option<i64>,
    pub recency_at_ms: i64,
    pub archived: bool,
    pub tokens_used: i64,
    pub source: String,
    pub thread_source: Option<String>,
    pub model: Option<String>,
    pub reasoning_effort: Option<String>,
    pub rollout_path: String,
}
