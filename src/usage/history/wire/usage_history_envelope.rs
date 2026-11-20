use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
pub(crate) struct UsageHistoryEnvelope<'a> {
    #[facet(rename = "type")]
    pub kind: String,
    pub timestamp: Option<String>,
    pub ordinal: Option<u64>,
    pub payload: RawJson<'a>,
}
