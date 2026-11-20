use super::BackupDirectoryPath;
use super::BackupManifest;
use super::BackupStatusReport;
use super::backup_global_files::collect_global_sources;
use super::backup_global_files::global_file_is_current;
use super::backup_manifest::BACKUP_MANIFEST_FILE;
use super::backup_paths::display_path;
use super::backup_sessions::all_threads;
use super::backup_sessions::plan_session_backup;
use eyre::Context;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub fn status(
    source: &Path,
    destination: &BackupDirectoryPath,
    config_path: &Path,
) -> eyre::Result<BackupStatusReport> {
    let source = fs::canonicalize(source)
        .with_context(|| format!("failed to resolve Codex home {}", source.display()))?;
    destination.validate_source(&source)?;
    let destination = destination.as_ref();
    let manifest_path = destination.join(BACKUP_MANIFEST_FILE);
    let manifest = BackupManifest::load(&manifest_path)?;
    let manifest_source_matches = manifest
        .as_ref()
        .is_some_and(|manifest| manifest.source == display_path(&source));
    let threads = all_threads(&source)?;
    let global_sources = collect_global_sources(&source)?;
    let mut source_session_ids = BTreeSet::new();
    let mut pending_sessions = 0;
    let mut pending_session_bytes = 0_u64;
    let mut active_sessions = 0;
    let mut archived_sessions = 0;
    let current_manifest = manifest.as_ref().filter(|_| manifest_source_matches);

    for thread in &threads {
        let work = plan_session_backup(&source, destination, thread, current_manifest)?;
        source_session_ids.insert(work.session_id.clone());
        if thread.archived {
            archived_sessions += 1;
        } else {
            active_sessions += 1;
        }
        if work.needs_write() {
            pending_sessions += 1;
            pending_session_bytes = pending_session_bytes.saturating_add(work.planned_bytes());
        }
    }

    let mut pending_global_files = 0;
    let mut pending_global_bytes = 0;
    let mut source_global_paths = BTreeSet::new();
    for global_source in &global_sources {
        source_global_paths.insert(global_source.relative.clone());
        let destination_file = destination.join(&global_source.relative);
        let is_current = current_manifest.is_some_and(|manifest| {
            global_file_is_current(manifest, global_source, &destination_file)
        });
        if !is_current {
            pending_global_files += 1;
            pending_global_bytes += global_source.signature.size;
        }
    }

    let tracked_sessions = manifest.as_ref().map_or(0, |manifest| {
        manifest
            .sessions
            .values()
            .filter(|record| record.present)
            .count()
    });
    let tracked_global_files = manifest.as_ref().map_or(0, |manifest| {
        manifest
            .global_files
            .values()
            .filter(|record| record.present)
            .count()
    });
    let removed_sessions_retained = manifest.as_ref().map_or(0, |manifest| {
        manifest
            .sessions
            .iter()
            .filter(|(session_id, record)| {
                record.present && !source_session_ids.contains(*session_id)
            })
            .count()
    });
    let removed_global_files_retained = manifest.as_ref().map_or(0, |manifest| {
        manifest
            .global_files
            .iter()
            .filter(|(relative, record)| record.present && !source_global_paths.contains(*relative))
            .count()
    });

    Ok(BackupStatusReport {
        source: display_path(&source),
        destination: display_path(destination),
        config_path: display_path(config_path),
        manifest_path: display_path(&manifest_path),
        destination_exists: destination.is_dir(),
        manifest_exists: manifest.is_some(),
        manifest_source_matches,
        last_backup_at: manifest.map(|manifest| manifest.completed_at),
        source_sessions: threads.len(),
        active_sessions,
        archived_sessions,
        tracked_sessions,
        pending_sessions,
        pending_session_bytes,
        source_global_files: global_sources.len(),
        tracked_global_files,
        pending_global_files,
        pending_global_bytes,
        removed_sessions_retained,
        removed_global_files_retained,
    })
}
