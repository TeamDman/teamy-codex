use super::UsageHistoryReportSource;
use super::usage_history_scan_state::UsageHistoryScanState;
use super::usage_history_storage::UsageHistoryStorage;
use super::usage_history_storage::read_header;
use super::wire::UsageHistoryBase;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use teamy_cancellation::CancellationScope;

pub(super) struct UsageHistoryReader<'a> {
    pub storage: &'a UsageHistoryStorage,
    pub owner: &'a str,
    pub cancellation: &'a CancellationScope,
    pub state: UsageHistoryScanState,
    pub sources: Vec<UsageHistoryReportSource>,
    pub visiting: BTreeSet<PathBuf>,
}

impl UsageHistoryReader<'_> {
    pub fn read(&mut self, path: &Path, prefix: Option<&UsageHistoryBase>) -> eyre::Result<()> {
        self.cancellation.bail_if_cancelled()?;
        let path = self.storage.allowed(path)?;
        if self.visiting.len() >= 128 || !self.visiting.insert(path.clone()) {
            eyre::bail!("cyclic or excessively deep history_base chain");
        }
        let result = self.read_segment(&path, prefix);
        self.visiting.remove(&path);
        result
    }

    fn read_segment(&mut self, path: &Path, prefix: Option<&UsageHistoryBase>) -> eyre::Result<()> {
        let header = read_header(path)?;
        if prefix.is_none() && header.id != self.owner {
            eyre::bail!("native metadata/thread owner mismatch");
        }
        let length = fs::metadata(path)?.len();
        let mut source = UsageHistoryReportSource {
            path: path.display().to_string(),
            bytes_at_open: length,
            cli_version: header.cli_version.clone(),
            prefix_ordinal_exclusive: prefix.map(|p| p.end_ordinal_exclusive),
            prefix_truncated: prefix.is_some_and(|p| p.end_byte_offset > length),
            ..UsageHistoryReportSource::default()
        };
        if let Some(base) = &header.history_base {
            let result = self
                .storage
                .base_path(base)
                .and_then(|base_path| self.read(&base_path, Some(base)));
            if let Err(error) = result {
                source.error = Some(error.to_string());
            }
        }
        self.cancellation.bail_if_cancelled()?;
        let limit = prefix.map_or(length, |p| p.end_byte_offset.min(length));
        if let Err(error) = self.state.scan(
            path,
            &header,
            limit,
            prefix.map(|p| p.end_ordinal_exclusive),
            self.owner,
            &mut source,
            self.cancellation,
        ) {
            source.error = Some(error.to_string());
        }
        self.cancellation.bail_if_cancelled()?;
        self.sources.push(source);
        Ok(())
    }
}
