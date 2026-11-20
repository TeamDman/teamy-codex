use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
pub(super) struct ToolCall<'a> {
    pub name: &'a str,
    pub arguments: Option<RawJson<'a>>,
}
