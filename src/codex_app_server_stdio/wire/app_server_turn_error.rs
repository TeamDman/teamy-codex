use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerTurnError {
    pub(crate) message: String,
}
