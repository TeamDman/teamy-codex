//! On-demand, read-only native usage history. No conversation content leaves this module.
mod usage_history_native_records;
mod usage_history_reader;
mod usage_history_report;
mod usage_history_report_source;
mod usage_history_report_thread_reconciliation;
mod usage_history_scan_candidate;
mod usage_history_scan_state;
mod usage_history_storage;
mod usage_history_storage_root;
mod wire;

use super::UsageQuery;
use super::observed_at;
use super::records::UsageExport;
use super::records::UsageTokens;
use super::records::query_usage_records;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use teamy_cancellation::CancellationScope;
use teamy_cancellation::CancellationToken;
use usage_history_native_records::UsageHistoryNativeRecords;
use usage_history_reader::UsageHistoryReader;
pub use usage_history_report::UsageHistoryReport;
pub use usage_history_report::UsageHistoryReport as HistoryReport;
pub use usage_history_report_source::UsageHistoryReportSource;
pub use usage_history_report_source::UsageHistoryReportSource as HistorySource;
pub use usage_history_report_thread_reconciliation::UsageHistoryReportThreadReconciliation;
pub use usage_history_report_thread_reconciliation::UsageHistoryReportThreadReconciliation as ThreadUsageReconciliation;
use usage_history_scan_state::UsageHistoryScanState;
use usage_history_storage::UsageHistoryStorage;

/// Query native history selected by read-only `SQLite` metadata and explicit prefix links.
/// Files are captured at their initial lengths; only usage/settings metadata is retained.
/// # Errors
/// Returns storage, invalid filter, conflicting response identity or arithmetic errors.
/// Missing/corrupt history segments become content-free coverage diagnostics.
pub fn query_history(home: &Path, query: &UsageQuery) -> eyre::Result<UsageHistoryReport> {
    CancellationToken::new()
        .with_scope(|cancellation| query_history_cancellable(home, query, &cancellation))
}

/// Query native history with cancellation local to this reader, never to a Codex thread.
/// # Errors
/// Returns the same failures as `query_history`, plus reader cancellation.
pub fn query_history_cancellable(
    home: &Path,
    query: &UsageQuery,
    cancellation: &CancellationScope,
) -> eyre::Result<UsageHistoryReport> {
    query.bounds()?;
    cancellation.bail_if_cancelled()?;
    let storage = UsageHistoryStorage::open(home, &query.threads)?;
    let missing_threads = query
        .threads
        .iter()
        .filter(|id| !storage.roots.iter().any(|r| &r.id == *id))
        .cloned()
        .collect();
    let mut candidates = Vec::new();
    let mut sources = Vec::new();
    let mut last_counters = BTreeMap::new();
    for root in &storage.roots {
        cancellation.bail_if_cancelled()?;
        let mut reader = UsageHistoryReader {
            storage: &storage,
            owner: &root.id,
            cancellation,
            state: UsageHistoryScanState::default(),
            sources: Vec::new(),
            visiting: BTreeSet::new(),
        };
        if let Err(error) = reader.read(&root.path, None) {
            reader.sources.push(UsageHistoryReportSource {
                path: root.path.display().to_string(),
                error: Some(error.to_string()),
                ..UsageHistoryReportSource::default()
            });
        }
        cancellation.bail_if_cancelled()?;
        candidates.extend(reader.state.records);
        last_counters.extend(reader.state.last_counters);
        sources.extend(reader.sources);
    }
    let collected = UsageHistoryNativeRecords::deduplicate(candidates)?;
    let mut untimed_records = 0;
    let mut untimed_tokens = UsageTokens::default();
    let mut owned_totals = BTreeMap::<String, i64>::new();
    let mut records = Vec::new();
    for record in collected.unique.into_values() {
        let total = owned_totals.entry(record.thread_id.clone()).or_default();
        *total = total
            .checked_add(record.tokens.total_tokens)
            .ok_or_else(|| eyre::eyre!("history total overflow"))?;
        if record.completed_at.is_empty() {
            untimed_records += 1;
            untimed_tokens.add(&record.tokens)?;
        } else {
            records.push(record);
        }
    }
    let export = UsageExport { schema_version: 1, accounting: "response-delta".to_owned(),
        provenance: "read-only native JSONL usage metadata; response IDs and preceding same-turn step contexts".to_owned(),
        coverage: "selected logical history prefixes; archived roots included; abandoned tails and descendant/fork usage excluded".to_owned(), records };
    let mut usage = query_usage_records(&export, query)?;
    "stored response usage plus validated legacy deltas; UTC [since,until); see history diagnostics".clone_into(&mut usage.scope);
    "see sources and signed reconciliation; no forced equality with cumulative snapshots"
        .clone_into(&mut usage.completeness);
    let reconciliation = storage
        .roots
        .iter()
        .map(|root| {
            let recorded = owned_totals.get(&root.id).copied().unwrap_or_default();
            Ok(UsageHistoryReportThreadReconciliation {
                thread_id: root.id.clone(),
                database_counter_at_query_start: root.counter,
                latest_log_counter: last_counters.get(&root.id).copied(),
                recorded_response_tokens: recorded,
                database_minus_recorded: root
                    .counter
                    .checked_sub(recorded)
                    .ok_or_else(|| eyre::eyre!("reconciliation overflow"))?,
            })
        })
        .collect::<eyre::Result<Vec<_>>>()?;
    Ok(UsageHistoryReport { schema_version: 1, observed_at: observed_at(),
        history_scope: "current logical history_base prefix chain; response ownership from stored thread IDs; no automatic child/fork expansion".to_owned(),
        attribution_basis: "explicit response model/effort when stored, otherwise preceding persisted same-turn step context; provider substitutions are not observable; legacy times are counter event times".to_owned(),
        modern_response_records: collected.modern, legacy_counter_delta_records: collected.legacy,
        duplicate_response_records_removed: collected.duplicates, suppressed_legacy_records: collected.suppressed,
        attribution_conflicts: collected.attribution_conflicts,
        untimed_records, untimed_tokens, missing_threads, sources, reconciliation, usage })
}
