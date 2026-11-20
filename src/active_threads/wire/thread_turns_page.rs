use super::ThreadTurnStatus;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct ThreadTurnsPage {
    pub(crate) data: Vec<ThreadTurnStatus>,
}
