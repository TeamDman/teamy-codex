use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerTextInput<'a> {
    #[facet(rename = "type")]
    pub(crate) kind: &'a str,
    pub(crate) text: &'a str,
}
