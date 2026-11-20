use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerRequestScope {
    #[facet(rename = "threadId")]
    pub(crate) thread_id: String,
    #[facet(rename = "turnId")]
    pub(crate) turn_id: Option<String>,
}
