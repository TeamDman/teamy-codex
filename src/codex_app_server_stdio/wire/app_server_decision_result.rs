use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerDecisionResult<'a> {
    pub(crate) decision: &'a str,
}
