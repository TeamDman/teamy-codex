use super::BackupFileSignature;
use super::BackupManifest;
use super::BackupManifestSession;
use super::BackupProgress;
use super::BackupSessionMetadata;
use super::BackupSessionResult;
use super::BackupSessionWork;
use super::backup_file_io::copy_file_atomic;
use super::backup_file_io::destination_matches_signature;
use super::backup_file_io::file_signature;
use super::backup_file_io::write_bytes_atomic;
use super::backup_paths::safe_session_id;
use super::backup_progress::format_bytes;
use crate::cli::thread::list::ThreadListArgs;
use crate::codex_state::ThreadSummary;
use crate::codex_state::list_threads;
use eyre::Context;
use eyre::ContextCompat;
use eyre::bail;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Instant;
use teamy_cancellation::CancellationScope;
use tracing::info;

const BACKUP_THREAD_LIMIT: usize = 1_000_000;

pub(super) fn all_threads(source: &Path) -> eyre::Result<Vec<ThreadSummary>> {
    list_threads(
        source,
        &ThreadListArgs {
            limit: Some(BACKUP_THREAD_LIMIT),
            active: false,
            observe: false,
            isolated: false,
            codex_bin: None,
            socket: None,
            all: true,
            archived: false,
        },
    )
}

pub(super) fn plan_session_backup(
    source: &Path,
    destination: &Path,
    thread: &ThreadSummary,
    manifest: Option<&BackupManifest>,
) -> eyre::Result<BackupSessionWork> {
    let session_id = safe_session_id(&thread.id)?;
    let session_directory = destination.join("sessions").join(&session_id);
    let metadata_path = session_directory.join("metadata.json");
    let rollout_source = resolve_rollout_source(source, &thread.rollout_path)?;
    let rollout_file =
        if rollout_source.as_deref().and_then(Path::extension) == Some(OsStr::new("zst")) {
            "rollout.jsonl.zst"
        } else {
            "rollout.jsonl"
        };
    let rollout_destination = session_directory.join(rollout_file);
    let rollout_signature = rollout_source.as_deref().map(file_signature).transpose()?;
    let metadata = session_metadata(thread, rollout_file, rollout_signature.clone());
    let metadata_bytes = facet_json::to_vec_pretty(&metadata)?;
    let metadata_changed =
        fs::read(&metadata_path).map_or(true, |existing| existing != metadata_bytes);
    let rollout_needs_copy = rollout_signature.as_ref().is_some_and(|signature| {
        !session_rollout_is_current(
            manifest.and_then(|value| value.sessions.get(&session_id)),
            signature,
            &rollout_destination,
            !metadata_changed,
        )
    });
    Ok(BackupSessionWork {
        session_id,
        archived: thread.archived,
        metadata_path,
        metadata_bytes,
        metadata_changed,
        rollout_source,
        rollout_destination,
        rollout_signature,
        rollout_needs_copy,
    })
}

fn session_rollout_is_current(
    manifest_record: Option<&BackupManifestSession>,
    signature: &BackupFileSignature,
    destination: &Path,
    checkpoint_metadata_current: bool,
) -> bool {
    if !destination_matches_signature(destination, signature) {
        return false;
    }
    let manifest_current = manifest_record.is_some_and(|record| {
        record.present
            && record
                .rollout
                .as_ref()
                .is_some_and(|rollout| rollout.signature == *signature)
    });
    manifest_current || checkpoint_metadata_current
}

fn session_metadata(
    thread: &ThreadSummary,
    rollout_file: &str,
    rollout_source_signature: Option<BackupFileSignature>,
) -> BackupSessionMetadata {
    BackupSessionMetadata {
        id: thread.id.clone(),
        title: thread.title.clone(),
        cwd: thread.cwd.clone(),
        created_at_ms: thread.created_at_ms,
        updated_at_ms: thread.updated_at_ms,
        recency_at_ms: thread.recency_at_ms,
        archived: thread.archived,
        tokens_used: thread.tokens_used,
        source: thread.source.clone(),
        thread_source: thread.thread_source.clone(),
        model: thread.model.clone(),
        reasoning_effort: thread.reasoning_effort.clone(),
        rollout_file: rollout_source_signature
            .as_ref()
            .map(|_| rollout_file.to_owned()),
        rollout_source_signature,
    }
}

fn resolve_rollout_source(source: &Path, raw_path: &str) -> eyre::Result<Option<PathBuf>> {
    let mut path = PathBuf::from(raw_path.strip_prefix(r"\\?\").unwrap_or(raw_path));
    if !path.is_file() {
        // Codex keeps the plain path in its state database after compression.
        if path.extension() != Some(OsStr::new("jsonl")) {
            return Ok(None);
        }
        path.set_extension("jsonl.zst");
        if !path.is_file() {
            return Ok(None);
        }
    }
    let canonical = fs::canonicalize(&path)
        .with_context(|| format!("failed to resolve rollout path {}", path.display()))?;
    if !canonical.starts_with(source) {
        bail!(
            "rollout path {} is outside Codex home {}",
            canonical.display(),
            source.display()
        );
    }
    Ok(Some(canonical))
}

pub(super) fn execute_session_backups(
    work: &[BackupSessionWork],
    parallel_jobs: usize,
    cancellation: &CancellationScope,
    progress: &BackupProgress,
) -> eyre::Result<Vec<BackupSessionResult>> {
    if work.is_empty() {
        return Ok(Vec::new());
    }
    let worker_count = parallel_jobs.min(work.len());
    let next_index = AtomicUsize::new(0);
    let processed_sessions = AtomicUsize::new(0);
    let results = Mutex::new(Vec::with_capacity(work.len()));
    let first_error = Mutex::new(None::<eyre::Report>);

    thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| {
                loop {
                    if cancellation.is_cancelled() {
                        break;
                    }
                    let work_index = next_index.fetch_add(1, Ordering::Relaxed);
                    let Some(session_work) = work.get(work_index) else {
                        break;
                    };
                    match execute_session_backup(
                        work_index,
                        work.len(),
                        session_work,
                        cancellation,
                        progress,
                    ) {
                        Ok(result) => {
                            results
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .push(result);
                            let processed = processed_sessions.fetch_add(1, Ordering::Relaxed) + 1;
                            if processed.is_multiple_of(50) || processed == work.len() {
                                progress.log_snapshot(processed, work.len());
                            }
                        }
                        Err(error) => {
                            let mut first_error =
                                first_error.lock().unwrap_or_else(PoisonError::into_inner);
                            if first_error.is_none() {
                                if !cancellation.is_cancelled() {
                                    cancellation.request_cancel("Parallel backup worker failed");
                                }
                                *first_error = Some(error);
                            }
                            break;
                        }
                    }
                }
            });
        }
    });

    if let Some(error) = first_error
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
    {
        return Err(error);
    }
    cancellation.bail_if_cancelled()?;
    let mut results = results.into_inner().unwrap_or_else(PoisonError::into_inner);
    if results.len() != work.len() {
        bail!(
            "parallel backup completed {} of {} planned sessions",
            results.len(),
            work.len()
        );
    }
    results.sort_by_key(|result| result.work_index);
    Ok(results)
}

fn execute_session_backup(
    work_index: usize,
    sessions_total: usize,
    work: &BackupSessionWork,
    cancellation: &CancellationScope,
    progress: &BackupProgress,
) -> eyre::Result<BackupSessionResult> {
    cancellation.bail_if_cancelled()?;
    let item_started_at = work.rollout_needs_copy.then(Instant::now);
    let item = work.rollout_needs_copy.then(|| progress.start_item());
    let mut bytes_copied = 0_u64;
    if work.needs_write() {
        let session_directory = work
            .metadata_path
            .parent()
            .context("session metadata path has no parent directory")?;
        fs::create_dir_all(session_directory).with_context(|| {
            format!(
                "failed to create normalized session directory {}",
                session_directory.display()
            )
        })?;
    }
    if work.rollout_needs_copy {
        let rollout_source = work
            .rollout_source
            .as_ref()
            .context("planned rollout copy has no source")?;
        let signature = work
            .rollout_signature
            .as_ref()
            .context("planned rollout copy has no signature")?;
        let item = item.context("planned rollout copy has no progress item")?;
        info!(
            session = work_index + 1,
            sessions_total,
            item,
            items_total = progress.totals.items,
            session_id = work.session_id,
            size = %format_bytes(signature.size),
            "Copying session rollout"
        );
        bytes_copied = bytes_copied.saturating_add(copy_file_atomic(
            rollout_source,
            &work.rollout_destination,
            cancellation,
            progress,
            item,
            item_started_at.context("planned rollout copy has no start time")?,
        )?);
    }
    if work.metadata_changed {
        write_bytes_atomic(&work.metadata_path, &work.metadata_bytes)?;
        bytes_copied = bytes_copied
            .saturating_add(u64::try_from(work.metadata_bytes.len()).unwrap_or(u64::MAX));
    }
    if let (Some(item), Some(item_started_at)) = (item, item_started_at) {
        progress.complete_item(item, item_started_at, bytes_copied);
    } else if bytes_copied > 0 {
        progress.complete_unitemized_bytes(bytes_copied);
    }
    Ok(BackupSessionResult {
        work_index,
        wrote_files: work.needs_write(),
        bytes_copied,
    })
}
