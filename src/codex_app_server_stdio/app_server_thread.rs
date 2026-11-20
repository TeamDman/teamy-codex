use facet::Facet;

/// Stable fields projected from an app-server `thread/list` row.
#[derive(Facet, Debug)]
pub struct AppServerThread {
    pub id: String,
    pub name: Option<String>,
    pub preview: Option<String>,
    pub cwd: Option<String>,
    #[facet(rename = "createdAt")]
    pub created_at: Option<i64>,
    #[facet(rename = "updatedAt")]
    pub updated_at: Option<i64>,
    #[facet(rename = "isPinned")]
    pub is_pinned: Option<bool>,
}
