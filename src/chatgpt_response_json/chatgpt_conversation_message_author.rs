use facet::Facet;

#[derive(Facet)]
pub(super) struct ChatgptConversationMessageAuthor {
    pub(super) role: String,
}
