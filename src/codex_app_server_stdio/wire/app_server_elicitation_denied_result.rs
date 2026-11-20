use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerElicitationDeniedResult<'a> {
    pub(crate) action: &'a str,
    pub(crate) content: Option<String>,
}
