use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerReadOnlySandboxPolicy<'a> {
    #[facet(rename = "type")]
    pub(crate) kind: &'a str,
    #[facet(rename = "networkAccess")]
    pub(crate) network_access: bool,
}
