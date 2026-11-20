use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerCompletedItem {
    #[facet(rename = "type")]
    pub(crate) kind: String,
    pub(crate) text: Option<String>,
    pub(crate) phase: Option<String>,
}
