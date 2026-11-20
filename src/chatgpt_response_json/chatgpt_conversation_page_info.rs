use facet::Facet;

#[derive(Facet)]
pub(super) struct ChatgptConversationPageInfo {
    pub(super) has_previous_page: bool,
    pub(super) has_next_page: bool,
}
