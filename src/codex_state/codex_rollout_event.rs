use facet::Facet;
use facet_json::RawJson;

#[derive(Facet, Debug)]
pub(super) struct CodexRolloutEvent<'a> {
    #[facet(rename = "type")]
    pub(super) kind: Option<RawJson<'a>>,
    pub(super) timestamp: Option<RawJson<'a>>,
    pub(super) payload: Option<RawJson<'a>>,
}
