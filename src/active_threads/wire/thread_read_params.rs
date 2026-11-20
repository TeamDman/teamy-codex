use facet::Facet;

#[derive(Facet)]
pub(crate) struct ThreadReadParams<'a> {
    #[facet(rename = "threadId")]
    pub(crate) thread_id: &'a str,
    #[facet(rename = "includeTurns")]
    pub(crate) include_turns: bool,
}
