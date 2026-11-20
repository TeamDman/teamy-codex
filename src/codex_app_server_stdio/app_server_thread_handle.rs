use facet::Facet;

/// A persisted thread created or resumed through the app-server protocol.
#[derive(Facet, Debug)]
pub struct AppServerThreadHandle {
    pub id: String,
    #[facet(rename = "sessionId")]
    pub session_id: Option<String>,
    pub ephemeral: bool,
}
