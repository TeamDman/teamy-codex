use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerThreadResumeParams<'a> {
    #[facet(rename = "threadId")]
    pub(crate) thread_id: &'a str,
}
