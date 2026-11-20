use super::ChatgptTranscriptMessage;
use facet::Facet;

#[derive(Facet, Debug)]
pub struct ChatgptTranscript {
    pub conversation_id: String,
    pub messages: Vec<ChatgptTranscriptMessage>,
}
