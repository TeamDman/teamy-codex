use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerRpcError<'a> {
    pub(crate) code: i32,
    pub(crate) message: &'a str,
}
