use facet::Facet;

#[derive(Facet, Debug)]
pub struct ThreadMessage {
    pub index: usize,
    pub timestamp: Option<String>,
    pub role: String,
    pub phase: Option<String>,
    pub text: String,
}
