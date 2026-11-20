use super::terminal_render::event_name;
use teamy_tracing::telemetry::RecordStore;
use teamy_tracing::telemetry::TelemetryRecord;

#[derive(Debug, Default)]
pub struct TelemetryCursor {
    next: u64,
    pub missed: u64,
    pub decisions: u64,
    pub results: u64,
}

impl TelemetryCursor {
    /// Read only records not already processed, accounting for evicted records.
    pub fn take(&mut self, store: &RecordStore) -> Vec<TelemetryRecord> {
        let stats = store.stats();
        let first = stats.accepted.saturating_sub(stats.records as u64);
        self.missed = self.missed.saturating_add(first.saturating_sub(self.next));
        let offset = usize::try_from(self.next.saturating_sub(first)).unwrap_or(usize::MAX);
        let records: Vec<_> = store.iter().skip(offset).cloned().collect();
        self.next = stats.accepted;
        for record in &records {
            match event_name(record) {
                "codex.tool_decision" => self.decisions = self.decisions.saturating_add(1),
                "codex.tool_result" => self.results = self.results.saturating_add(1),
                _ => {}
            }
        }
        records
    }
}
