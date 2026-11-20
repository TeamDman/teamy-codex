use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerObserverRequest<'a, P> {
    pub(crate) id: u64,
    pub(crate) method: &'a str,
    pub(crate) params: P,
}
