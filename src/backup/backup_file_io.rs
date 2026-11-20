use super::BackupFileSignature;
use super::BackupProgress;
use eyre::Context;
use facet::Facet;
use std::fs;
use std::fs::File;
use std::io::Read;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::process::id;
use std::time::Instant;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;
use teamy_cancellation::CancellationScope;

const COPY_BUFFER_BYTES: usize = 1024 * 1024;
const COPY_PROGRESS_BYTES: u64 = 256 * 1024 * 1024;

pub(super) fn file_signature(path: &Path) -> eyre::Result<BackupFileSignature> {
    let metadata = fs::metadata(path)
        .with_context(|| format!("failed to inspect source file {}", path.display()))?;
    let modified_unix_ms = metadata
        .modified()
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .and_then(|duration| i64::try_from(duration.as_millis()).ok());
    Ok(BackupFileSignature {
        size: metadata.len(),
        modified_unix_ms,
    })
}

pub(super) fn copy_file_atomic(
    source: &Path,
    destination: &Path,
    cancellation: &CancellationScope,
    progress: &BackupProgress,
    item: usize,
    item_started_at: Instant,
) -> eyre::Result<u64> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let temporary = temporary_path(destination);
    let result = (|| -> eyre::Result<()> {
        let mut input = File::open(source)
            .with_context(|| format!("failed to open source file {}", source.display()))?;
        let mut output = File::create(&temporary)
            .with_context(|| format!("failed to create {}", temporary.display()))?;
        let total_bytes = input.metadata()?.len();
        let mut copied_bytes = 0_u64;
        let mut next_progress_bytes = COPY_PROGRESS_BYTES;
        let mut buffer = vec![0_u8; COPY_BUFFER_BYTES];
        loop {
            cancellation.bail_if_cancelled()?;
            let read_bytes = input
                .read(&mut buffer)
                .with_context(|| format!("failed to read {}", source.display()))?;
            if read_bytes == 0 {
                break;
            }
            output
                .write_all(&buffer[..read_bytes])
                .with_context(|| format!("failed to copy {}", source.display()))?;
            copied_bytes = copied_bytes.saturating_add(
                u64::try_from(read_bytes).expect("copy buffer length always fits in u64"),
            );
            if copied_bytes >= next_progress_bytes && copied_bytes < total_bytes {
                progress.log_file_progress(item, source, copied_bytes, item_started_at);
                next_progress_bytes = next_progress_bytes.saturating_add(COPY_PROGRESS_BYTES);
            }
        }
        cancellation.bail_if_cancelled()?;
        output.sync_all().with_context(|| {
            format!(
                "failed to flush temporary backup file {}",
                temporary.display()
            )
        })?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    replace_file(&temporary, destination)?;
    Ok(fs::metadata(destination)?.len())
}

pub(super) fn destination_matches_signature(
    destination: &Path,
    signature: &BackupFileSignature,
) -> bool {
    fs::metadata(destination)
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() == signature.size)
}

pub(super) fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> eyre::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let temporary = temporary_path(path);
    let result = (|| -> eyre::Result<()> {
        let mut file = File::create(&temporary)
            .with_context(|| format!("failed to create {}", temporary.display()))?;
        file.write_all(bytes)
            .with_context(|| format!("failed to write {}", temporary.display()))?;
        file.sync_all()
            .with_context(|| format!("failed to flush {}", temporary.display()))?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    replace_file(&temporary, path)
}

pub(super) fn write_json_atomic<T: Facet<'static>>(path: &Path, value: &T) -> eyre::Result<()> {
    let bytes = facet_json::to_vec_pretty(value).wrap_err("failed to serialize JSON")?;
    write_bytes_atomic(path, &bytes)
}

fn replace_file(temporary: &Path, destination: &Path) -> eyre::Result<()> {
    if destination.exists() {
        fs::remove_file(destination)
            .with_context(|| format!("failed to replace {}", destination.display()))?;
    }
    fs::rename(temporary, destination).with_context(|| {
        format!(
            "failed to move temporary backup {} to {}",
            temporary.display(),
            destination.display()
        )
    })?;
    Ok(())
}

fn temporary_path(path: &Path) -> PathBuf {
    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let file_name = path.file_name().map_or_else(
        || "backup".to_owned(),
        |file_name| file_name.to_string_lossy().into_owned(),
    );
    path.with_file_name(format!(".{file_name}.teamy-codex-{}-{suffix}.tmp", id()))
}
