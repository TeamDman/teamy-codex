use facet::Facet;

#[derive(Facet, Debug)]
pub struct ChatgptTranscriptMessage {
    /// Zero-based position in the source response's `messages` array.
    pub source_index: usize,
    pub role: String,
    /// Preserve each text part exactly, without introducing separators.
    pub parts: Vec<String>,
}
