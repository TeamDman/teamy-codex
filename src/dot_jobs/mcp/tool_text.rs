use facet::Facet;

#[derive(Facet)]
pub(super) struct ToolText {
    #[facet(rename = "type")]
    pub kind: &'static str,
    pub text: String,
}
