use facet::Facet;
use facet_json::RawJson;

#[derive(Facet, Debug)]
pub(super) struct CodexRolloutEventPayload<'a> {
    #[facet(rename = "type")]
    pub(super) kind: Option<RawJson<'a>>,
    pub(super) message: Option<RawJson<'a>>,
    pub(super) phase: Option<RawJson<'a>>,
}
