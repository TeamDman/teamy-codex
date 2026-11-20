use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
pub(super) struct ChatgptConversationMessageTextContent<'a> {
    pub(super) content_type: String,
    pub(super) parts: Vec<RawJson<'a>>,
}
