use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
pub(super) struct ChatgptConversationMessage<'a> {
    pub(super) id: RawJson<'a>,
    pub(super) author: RawJson<'a>,
    pub(super) channel: Option<RawJson<'a>>,
    pub(super) recipient: Option<RawJson<'a>>,
    pub(super) end_turn: Option<RawJson<'a>>,
    pub(super) status: Option<RawJson<'a>>,
    pub(super) content: Option<RawJson<'a>>,
}
