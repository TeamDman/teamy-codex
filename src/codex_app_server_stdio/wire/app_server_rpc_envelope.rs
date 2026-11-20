use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
pub(crate) struct AppServerRpcEnvelope<'a> {
    pub(crate) id: Option<RawJson<'a>>,
    pub(crate) method: Option<String>,
    pub(crate) params: Option<RawJson<'a>>,
    pub(crate) result: Option<RawJson<'a>>,
    pub(crate) error: Option<RawJson<'a>>,
}
