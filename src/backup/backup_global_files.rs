use super::BackupGlobalSourceFile;
use super::BackupManifest;
use super::backup_file_io::destination_matches_signature;
use super::backup_file_io::file_signature;
use super::backup_paths::relative_path_string;
use eyre::Context;
use std::fs;
use std::path::Path;

const GLOBAL_FILES: [&str; 3] = ["config.toml", "history.jsonl", "session_index.jsonl"];
const GLOBAL_DIRECTORIES: [&str; 3] = ["memories", "attachments", "generated_images"];

pub(super) fn collect_global_sources(source: &Path) -> eyre::Result<Vec<BackupGlobalSourceFile>> {
    let mut files = Vec::new();
    for relative in GLOBAL_FILES {
        let path = source.join(relative);
        if path.is_file() {
            files.push(BackupGlobalSourceFile {
                signature: file_signature(&path)?,
                source: path,
                relative: format!("global/{relative}"),
            });
        }
    }
    for directory in GLOBAL_DIRECTORIES {
        let path = source.join(directory);
        if path.is_dir() {
            collect_global_directory(source, &path, &mut files)?;
        }
    }
    files.sort_by(|left, right| left.relative.cmp(&right.relative));
    Ok(files)
}

fn collect_global_directory(
    source: &Path,
    directory: &Path,
    files: &mut Vec<BackupGlobalSourceFile>,
) -> eyre::Result<()> {
    for entry in fs::read_dir(directory)
        .with_context(|| format!("failed to enumerate {}", directory.display()))?
    {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            collect_global_directory(source, &path, files)?;
        } else if file_type.is_file() {
            let relative = path
                .strip_prefix(source)
                .with_context(|| format!("{} is outside {}", path.display(), source.display()))
                .map(relative_path_string)?;
            files.push(BackupGlobalSourceFile {
                signature: file_signature(&path)?,
                source: path,
                relative: format!("global/{relative}"),
            });
        }
    }
    Ok(())
}

pub(super) fn global_file_is_current(
    manifest: &BackupManifest,
    source: &BackupGlobalSourceFile,
    destination: &Path,
) -> bool {
    manifest
        .global_files
        .get(&source.relative)
        .is_some_and(|record| {
            record.present
                && record.signature == source.signature
                && destination_matches_signature(destination, &source.signature)
        })
}
