use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerTurnInterruptParams<'a> {
    #[facet(rename = "threadId")]
    pub(crate) thread_id: &'a str,
    #[facet(rename = "turnId")]
    pub(crate) turn_id: &'a str,
}
