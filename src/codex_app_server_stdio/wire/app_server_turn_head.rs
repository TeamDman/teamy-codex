use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerTurnHead {
    pub(crate) id: String,
    pub(crate) status: String,
}
