use super::BackupDirectoryPath;
use super::BackupGlobalSourceFile;
use super::BackupManifest;
use super::BackupManifestGlobalFile;
use super::BackupManifestSession;
use super::BackupNowReport;
use super::BackupProgress;
use super::BackupSessionWork;
use super::BackupWorkTotals;
use super::backup_file_io::copy_file_atomic;
use super::backup_file_io::file_signature;
use super::backup_file_io::write_json_atomic;
use super::backup_global_files::collect_global_sources;
use super::backup_global_files::global_file_is_current;
use super::backup_manifest::BACKUP_MANIFEST_FILE;
use super::backup_manifest::BACKUP_MANIFEST_VERSION;
use super::backup_paths::display_path;
use super::backup_progress::format_bytes;
use super::backup_progress::format_duration;
use super::backup_sessions::all_threads;
use super::backup_sessions::execute_session_backups;
use super::backup_sessions::plan_session_backup;
use chrono::Utc;
use eyre::Context;
use eyre::bail;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::Instant;
use teamy_cancellation::CancellationScope;
use tracing::info;

const MAX_BACKUP_JOBS: usize = 64;

pub fn default_backup_jobs() -> usize {
    thread::available_parallelism().map_or(1, |parallelism| parallelism.get().min(4))
}

#[expect(
    clippy::too_many_lines,
    reason = "the backup transaction keeps manifest updates and source enumeration together"
)]
pub fn run_backup(
    source: &Path,
    destination: &BackupDirectoryPath,
    cancellation: &CancellationScope,
    parallel_jobs: usize,
) -> eyre::Result<BackupNowReport> {
    if !(1..=MAX_BACKUP_JOBS).contains(&parallel_jobs) {
        bail!("--jobs must be between 1 and {MAX_BACKUP_JOBS}");
    }
    let source = fs::canonicalize(source)
        .with_context(|| format!("failed to resolve Codex home {}", source.display()))?;
    destination.validate_source(&source)?;
    let destination = destination.as_ref();
    fs::create_dir_all(destination).with_context(|| {
        format!(
            "failed to create backup destination {}",
            destination.display()
        )
    })?;

    let manifest_path = destination.join(BACKUP_MANIFEST_FILE);
    let previous_manifest = BackupManifest::load(&manifest_path)?
        .filter(|manifest| manifest.source == display_path(&source));
    let mut manifest = previous_manifest.unwrap_or_else(|| BackupManifest {
        format_version: BACKUP_MANIFEST_VERSION,
        source: display_path(&source),
        completed_at: String::new(),
        sessions: BTreeMap::new(),
        global_files: BTreeMap::new(),
    });
    manifest.format_version = BACKUP_MANIFEST_VERSION;
    manifest.source = display_path(&source);

    let threads = all_threads(&source)?;
    let session_work = threads
        .iter()
        .map(|thread| plan_session_backup(&source, destination, thread, Some(&manifest)))
        .collect::<eyre::Result<Vec<_>>>()?;
    let global_sources = collect_global_sources(&source)?;
    let totals = backup_work_totals(&session_work, &global_sources, destination, &manifest);
    let progress = BackupProgress::new(totals);
    info!(
        source = %source.display(),
        destination = %destination.display(),
        parallel_jobs,
        sessions_total = threads.len(),
        items_total = totals.items,
        bytes_total = %format_bytes(totals.bytes),
        bytes_remaining = %format_bytes(totals.bytes),
        "Backup started"
    );
    let mut seen_sessions = BTreeSet::new();
    let mut sessions_copied = 0;
    let mut sessions_skipped = 0;
    let mut bytes_copied = 0_u64;
    let mut active_sessions = 0;
    let mut archived_sessions = 0;

    let session_results =
        execute_session_backups(&session_work, parallel_jobs, cancellation, &progress)?;
    for result in session_results {
        let work = &session_work[result.work_index];
        if result.wrote_files {
            sessions_copied += 1;
            bytes_copied = bytes_copied.saturating_add(result.bytes_copied);
        } else {
            sessions_skipped += 1;
        }
        if work.archived {
            archived_sessions += 1;
        } else {
            active_sessions += 1;
        }
        manifest.sessions.insert(
            work.session_id.clone(),
            BackupManifestSession {
                present: true,
                archived: work.archived,
                rollout: work.rollout_record(),
            },
        );
        seen_sessions.insert(work.session_id.clone());
    }

    for (session_id, record) in &mut manifest.sessions {
        if !seen_sessions.contains(session_id) {
            record.present = false;
        }
    }

    info!(
        global_files_total = global_sources.len(),
        "Session backup complete; backing up global files"
    );
    let mut seen_global_files = BTreeSet::new();
    let mut global_files_copied = 0;
    let mut global_files_skipped = 0;
    for global_source in &global_sources {
        cancellation.bail_if_cancelled()?;
        let destination_file = destination.join(&global_source.relative);
        if global_file_is_current(&manifest, global_source, &destination_file) {
            global_files_skipped += 1;
        } else {
            let item_started_at = Instant::now();
            let item = progress.start_item();
            info!(
                item,
                items_total = progress.totals.items,
                file = global_source.relative,
                size = %format_bytes(global_source.signature.size),
                "Copying global file"
            );
            let copied = copy_file_atomic(
                &global_source.source,
                &destination_file,
                cancellation,
                &progress,
                item,
                item_started_at,
            )?;
            bytes_copied = bytes_copied.saturating_add(copied);
            global_files_copied += 1;
            progress.complete_item(item, item_started_at, copied);
        }
        manifest.global_files.insert(
            global_source.relative.clone(),
            BackupManifestGlobalFile {
                present: true,
                signature: file_signature(&global_source.source)?,
            },
        );
        seen_global_files.insert(global_source.relative.clone());
    }
    for (relative, record) in &mut manifest.global_files {
        if !seen_global_files.contains(relative) {
            record.present = false;
        }
    }

    manifest.completed_at = Utc::now().to_rfc3339();
    write_json_atomic(&manifest_path, &manifest)?;
    let removed_sessions_retained = manifest
        .sessions
        .values()
        .filter(|record| !record.present)
        .count();
    let removed_global_files_retained = manifest
        .global_files
        .values()
        .filter(|record| !record.present)
        .count();

    info!(
        sessions_copied,
        sessions_skipped,
        global_files_copied,
        global_files_skipped,
        bytes_copied = %format_bytes(bytes_copied),
        elapsed = %format_duration(progress.started_at.elapsed()),
        manifest = %manifest_path.display(),
        "Backup complete"
    );

    Ok(BackupNowReport {
        source: display_path(&source),
        destination: display_path(destination),
        parallel_jobs,
        sessions_scanned: threads.len(),
        active_sessions,
        archived_sessions,
        sessions_copied,
        sessions_skipped,
        global_files_scanned: global_sources.len(),
        global_files_copied,
        global_files_skipped,
        bytes_copied,
        removed_sessions_retained,
        removed_global_files_retained,
        manifest_path: display_path(&manifest_path),
        completed_at: manifest.completed_at,
    })
}

fn backup_work_totals(
    session_work: &[BackupSessionWork],
    global_sources: &[BackupGlobalSourceFile],
    destination: &Path,
    manifest: &BackupManifest,
) -> BackupWorkTotals {
    let mut totals = BackupWorkTotals::default();
    for work in session_work.iter().filter(|work| work.needs_write()) {
        if work.rollout_needs_copy {
            totals.items = totals.items.saturating_add(1);
        }
        totals.bytes = totals.bytes.saturating_add(work.planned_bytes());
    }
    for global_source in global_sources {
        let destination_file = destination.join(&global_source.relative);
        if !global_file_is_current(manifest, global_source, &destination_file) {
            totals.items = totals.items.saturating_add(1);
            totals.bytes = totals.bytes.saturating_add(global_source.signature.size);
        }
    }
    totals
}

#[cfg(test)]
#[path = "run_backup_tests.rs"]
mod tests;
