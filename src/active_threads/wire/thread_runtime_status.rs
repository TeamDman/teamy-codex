use facet::Facet;

#[derive(Facet)]
pub(crate) struct ThreadRuntimeStatus {
    #[facet(rename = "type")]
    pub(crate) kind: String,
    #[facet(rename = "activeFlags")]
    pub(crate) active_flags: Option<Vec<String>>,
}
