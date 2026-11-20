use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
pub(super) struct ChatgptConversationResponse<'a> {
    pub(super) conversation_id: RawJson<'a>,
    pub(super) messages: Vec<RawJson<'a>>,
    pub(super) page_info: RawJson<'a>,
    pub(super) async_status: Option<RawJson<'a>>,
    pub(super) context_truncation_continuation: Option<RawJson<'a>>,
}
