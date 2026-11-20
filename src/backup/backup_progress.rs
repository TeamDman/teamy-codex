use super::BackupProgressEstimates;
use super::BackupProgressState;
use super::BackupWorkTotals;
use std::path::Path;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::time::Duration;
use std::time::Instant;
use tracing::info;

#[derive(Debug)]
pub(super) struct BackupProgress {
    pub(super) started_at: Instant,
    pub(super) totals: BackupWorkTotals,
    state: Mutex<BackupProgressState>,
}

impl BackupProgress {
    pub(super) fn new(totals: BackupWorkTotals) -> Self {
        Self {
            started_at: Instant::now(),
            totals,
            state: Mutex::new(BackupProgressState::default()),
        }
    }

    fn observed_bytes(state: &BackupProgressState) -> u64 {
        state
            .in_flight_bytes
            .values()
            .fold(state.completed_bytes, |total, bytes| {
                total.saturating_add(*bytes)
            })
    }

    fn estimates(&self, state: &BackupProgressState) -> BackupProgressEstimates {
        BackupProgressEstimates::calculate(
            self.started_at.elapsed(),
            state.completed_items,
            self.totals.items,
            Self::observed_bytes(state),
            self.totals.bytes,
        )
    }

    pub(super) fn start_item(&self) -> usize {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.started_items = state.started_items.saturating_add(1);
        let item = state.started_items;
        state.in_flight_bytes.insert(item, 0);
        item
    }

    pub(super) fn log_file_progress(
        &self,
        item: usize,
        source: &Path,
        current_item_bytes: u64,
        item_started_at: Instant,
    ) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.in_flight_bytes.insert(item, current_item_bytes);
        let observed_bytes = Self::observed_bytes(&state);
        let estimates = self.estimates(&state);
        info!(
            source = %source.display(),
            items_completed = state.completed_items,
            items_total = self.totals.items,
            bytes_copied = %format_bytes(observed_bytes),
            bytes_total = %format_bytes(self.totals.bytes),
            bytes_remaining = %format_bytes(estimates.bytes_remaining),
            bytes_per_second = %format_optional_rate(estimates.bytes_per_second),
            current_item_time = %format_duration(item_started_at.elapsed()),
            average_time_per_item = %format_optional_duration(estimates.average_time_per_item),
            eta_from_items = %format_optional_duration(estimates.eta_from_items),
            eta_from_bytes = %format_optional_duration(estimates.eta_from_bytes),
            "Backup file copy progress"
        );
    }

    pub(super) fn complete_item(&self, item: usize, item_started_at: Instant, bytes_copied: u64) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.completed_items = state.completed_items.saturating_add(1);
        state.completed_bytes = state.completed_bytes.saturating_add(bytes_copied);
        state.in_flight_bytes.remove(&item);
        let estimates = self.estimates(&state);
        info!(
            items_completed = state.completed_items,
            items_total = self.totals.items,
            last_item_time = %format_duration(item_started_at.elapsed()),
            average_time_per_item = %format_optional_duration(estimates.average_time_per_item),
            eta_from_items = %format_optional_duration(estimates.eta_from_items),
            bytes_copied = %format_bytes(Self::observed_bytes(&state)),
            bytes_total = %format_bytes(self.totals.bytes),
            bytes_remaining = %format_bytes(estimates.bytes_remaining),
            bytes_per_second = %format_optional_rate(estimates.bytes_per_second),
            eta_from_bytes = %format_optional_duration(estimates.eta_from_bytes),
            "Backup item complete"
        );
    }

    pub(super) fn complete_unitemized_bytes(&self, bytes_copied: u64) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.completed_bytes = state.completed_bytes.saturating_add(bytes_copied);
    }

    pub(super) fn log_snapshot(&self, sessions_processed: usize, sessions_total: usize) {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let estimates = self.estimates(&state);
        info!(
            sessions_processed,
            sessions_total,
            items_completed = state.completed_items,
            items_total = self.totals.items,
            average_time_per_item = %format_optional_duration(estimates.average_time_per_item),
            eta_from_items = %format_optional_duration(estimates.eta_from_items),
            bytes_copied = %format_bytes(Self::observed_bytes(&state)),
            bytes_total = %format_bytes(self.totals.bytes),
            bytes_remaining = %format_bytes(estimates.bytes_remaining),
            bytes_per_second = %format_optional_rate(estimates.bytes_per_second),
            eta_from_bytes = %format_optional_duration(estimates.eta_from_bytes),
            "Backup progress"
        );
    }
}

pub(super) fn format_bytes(bytes: u64) -> String {
    const KIBIBYTE: u64 = 1024;
    const MEBIBYTE: u64 = 1024 * KIBIBYTE;
    const GIBIBYTE: u64 = 1024 * MEBIBYTE;

    let (unit_bytes, unit) = if bytes >= GIBIBYTE {
        (GIBIBYTE, "GiB")
    } else if bytes >= MEBIBYTE {
        (MEBIBYTE, "MiB")
    } else if bytes >= KIBIBYTE {
        (KIBIBYTE, "KiB")
    } else {
        return format!("{bytes} B");
    };
    let whole = bytes / unit_bytes;
    let hundredths = (bytes % unit_bytes) * 100 / unit_bytes;
    format!("{whole}.{hundredths:02} {unit}")
}

pub(super) fn format_duration(duration: Duration) -> String {
    if duration.as_secs() == 0 {
        return format!("{}ms", duration.as_millis());
    }
    let seconds = duration.as_secs();
    let hours = seconds / 3600;
    let minutes = seconds % 3600 / 60;
    let seconds = seconds % 60;
    if hours > 0 {
        format!("{hours}h {minutes:02}m {seconds:02}s")
    } else {
        format!("{minutes}m {seconds:02}s")
    }
}

fn format_optional_duration(duration: Option<Duration>) -> String {
    duration.map_or_else(|| "calculating".to_owned(), format_duration)
}

fn format_rate(bytes_per_second: u64) -> String {
    format!("{}/s", format_bytes(bytes_per_second))
}

fn format_optional_rate(bytes_per_second: Option<u64>) -> String {
    bytes_per_second.map_or_else(|| "calculating".to_owned(), format_rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_progress_counts_every_in_flight_worker() {
        let mut state = BackupProgressState {
            completed_bytes: 100,
            ..BackupProgressState::default()
        };
        state.in_flight_bytes.insert(1, 200);
        state.in_flight_bytes.insert(2, 300);
        assert_eq!(BackupProgress::observed_bytes(&state), 600);
    }
}
