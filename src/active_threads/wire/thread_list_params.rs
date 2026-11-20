use facet::Facet;

#[derive(Facet)]
pub(crate) struct ThreadListParams<'a> {
    pub(crate) limit: u32,
    pub(crate) cursor: Option<&'a str>,
    #[facet(rename = "sourceKinds")]
    pub(crate) source_kinds: Vec<&'a str>,
    #[facet(rename = "useStateDbOnly")]
    pub(crate) use_state_db_only: bool,
    pub(crate) archived: bool,
}
