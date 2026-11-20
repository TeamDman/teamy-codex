use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerThreadStartParams<'a> {
    pub(crate) cwd: &'a str,
    pub(crate) ephemeral: bool,
    pub(crate) sandbox: &'a str,
    #[facet(rename = "serviceName")]
    pub(crate) service_name: &'a str,
}
