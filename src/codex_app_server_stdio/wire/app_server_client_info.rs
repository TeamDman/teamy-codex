use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerClientInfo<'a> {
    pub(crate) name: &'a str,
    pub(crate) title: &'a str,
    pub(crate) version: &'a str,
}
