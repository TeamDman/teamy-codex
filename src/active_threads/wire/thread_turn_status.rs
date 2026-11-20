use facet::Facet;

#[derive(Facet)]
pub(crate) struct ThreadTurnStatus {
    pub(crate) status: String,
}
