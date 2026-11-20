use std::time::Duration;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct BackupProgressEstimates {
    pub(super) bytes_remaining: u64,
    pub(super) bytes_per_second: Option<u64>,
    pub(super) average_time_per_item: Option<Duration>,
    pub(super) eta_from_items: Option<Duration>,
    pub(super) eta_from_bytes: Option<Duration>,
}

impl BackupProgressEstimates {
    pub(super) fn calculate(
        elapsed: Duration,
        completed_items: usize,
        total_items: usize,
        observed_bytes: u64,
        total_bytes: u64,
    ) -> Self {
        let elapsed_ms = elapsed.as_millis().max(1);
        let bytes_remaining = total_bytes.saturating_sub(observed_bytes);
        let bytes_per_second = (observed_bytes > 0).then(|| {
            let rate = u128::from(observed_bytes).saturating_mul(1000) / elapsed_ms;
            u64::try_from(rate).unwrap_or(u64::MAX)
        });
        let eta_from_bytes = bytes_per_second.filter(|rate| *rate > 0).map(|rate| {
            duration_from_millis(u128::from(bytes_remaining) * 1000 / u128::from(rate))
        });
        let average_time_per_item = (completed_items > 0).then(|| {
            duration_from_millis(elapsed_ms / u128::try_from(completed_items).unwrap_or(u128::MAX))
        });
        let remaining_items = total_items.saturating_sub(completed_items);
        let eta_from_items = average_time_per_item.map(|average| {
            duration_from_millis(
                average
                    .as_millis()
                    .saturating_mul(u128::try_from(remaining_items).unwrap_or(u128::MAX)),
            )
        });
        Self {
            bytes_remaining,
            bytes_per_second,
            average_time_per_item,
            eta_from_items,
            eta_from_bytes,
        }
    }
}

fn duration_from_millis(milliseconds: u128) -> Duration {
    Duration::from_millis(u64::try_from(milliseconds).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_estimates_report_rate_and_both_eta_models() {
        let estimates =
            BackupProgressEstimates::calculate(Duration::from_secs(10), 2, 4, 500, 1_000);
        assert_eq!(estimates.bytes_remaining, 500);
        assert_eq!(estimates.bytes_per_second, Some(50));
        assert_eq!(
            estimates.average_time_per_item,
            Some(Duration::from_secs(5))
        );
        assert_eq!(estimates.eta_from_items, Some(Duration::from_secs(10)));
        assert_eq!(estimates.eta_from_bytes, Some(Duration::from_secs(10)));
    }
}
