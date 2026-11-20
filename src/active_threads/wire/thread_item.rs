use facet::Facet;

#[derive(Facet)]
pub(crate) struct ThreadItem {
    #[facet(rename = "type")]
    pub(crate) kind: String,
    pub(crate) id: String,
    pub(crate) command: Option<String>,
    pub(crate) status: Option<String>,
}
