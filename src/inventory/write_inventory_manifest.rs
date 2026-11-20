use eyre::Context;
use eyre::ContextCompat;
use std::fs;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::process;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::MOVEFILE_REPLACE_EXISTING;
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::MOVEFILE_WRITE_THROUGH;
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::MoveFileExW;
#[cfg(windows)]
use windows::core::HSTRING;

pub(super) fn write_manifest_atomic(
    path: &Path,
    bytes: &[u8],
    overwrite: bool,
) -> eyre::Result<()> {
    let parent = path
        .parent()
        .context("manifest path has no parent directory")?;
    fs::create_dir_all(parent)
        .wrap_err_with(|| format!("failed to create manifest directory {}", parent.display()))?;
    let temporary = temporary_path(path);
    let write_result = (|| -> eyre::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .wrap_err_with(|| format!("failed to create {}", temporary.display()))?;
        file.write_all(bytes)
            .wrap_err_with(|| format!("failed to write {}", temporary.display()))?;
        file.sync_all()
            .wrap_err_with(|| format!("failed to flush {}", temporary.display()))?;
        install_manifest(&temporary, path, overwrite)
    })();
    if write_result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    write_result
}

fn install_manifest(temporary: &Path, destination: &Path, overwrite: bool) -> eyre::Result<()> {
    if overwrite {
        return replace_manifest(temporary, destination);
    }
    fs::hard_link(temporary, destination).wrap_err_with(|| {
        if destination.exists() {
            format!(
                "manifest {} already exists; pass --overwrite-manifest to replace it atomically",
                destination.display()
            )
        } else {
            format!(
                "failed to atomically install manifest {} without overwrite",
                destination.display()
            )
        }
    })?;
    fs::remove_file(temporary)
        .wrap_err_with(|| format!("failed to remove {}", temporary.display()))?;
    Ok(())
}

#[cfg(windows)]
fn replace_manifest(temporary: &Path, destination: &Path) -> eyre::Result<()> {
    // SAFETY: both paths are live, NUL-free HSTRING values and no pointers or
    // handles escape this synchronous call.
    unsafe {
        MoveFileExW(
            &HSTRING::from(temporary.to_string_lossy().into_owned()),
            &HSTRING::from(destination.to_string_lossy().into_owned()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    }
    .wrap_err_with(|| {
        format!(
            "failed to atomically replace manifest {}",
            destination.display()
        )
    })
}

#[cfg(not(windows))]
fn replace_manifest(temporary: &Path, destination: &Path) -> eyre::Result<()> {
    fs::rename(temporary, destination).wrap_err_with(|| {
        format!(
            "failed to atomically replace manifest {}",
            destination.display()
        )
    })
}

fn temporary_path(path: &Path) -> PathBuf {
    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let file_name = path.file_name().map_or_else(
        || String::from("inventory-manifest"),
        |file_name| file_name.to_string_lossy().into_owned(),
    );
    path.with_file_name(format!(
        ".{file_name}.teamy-codex-{}-{suffix}.tmp",
        process::id()
    ))
}
