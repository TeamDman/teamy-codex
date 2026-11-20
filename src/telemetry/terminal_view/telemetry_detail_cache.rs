use super::TelemetryToolCallLink;

/// Cached rows and identity fingerprint; unrelated incoming events do not rebuild text.
#[derive(Debug)]
pub struct TelemetryDetailCache {
    pub id: u64,
    pub width: u16,
    pub version: u64,
    pub records: usize,
    pub link: Option<TelemetryToolCallLink>,
    pub rows: Vec<String>,
}
