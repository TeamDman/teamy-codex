use super::InventoryRow;
use super::inventory_manifest_file::InventoryManifestFile;
use super::inventory_manifest_sqlite::InventoryManifestSqlite;
use super::inventory_manifest_sqlite_column::InventoryManifestSqliteColumn;
use super::inventory_manifest_tool::InventoryManifestTool;
use super::inventory_paths::display_path;
use eyre::Context;
use rusqlite::Connection;
use sha2::Digest;
use sha2::Sha256;
use std::env::current_exe;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

pub(super) fn semantic_rows_sha256(rows: &[InventoryRow]) -> eyre::Result<String> {
    let canonical = facet_json::to_vec(rows).wrap_err("failed to canonicalize inventory rows")?;
    Ok(format!("{:x}", Sha256::digest(canonical)))
}

pub(super) fn sqlite_manifest(
    connection: &Connection,
    database_path: &Path,
    columns: Vec<InventoryManifestSqliteColumn>,
) -> eyre::Result<InventoryManifestSqlite> {
    let sqlite_version = connection.query_row("SELECT sqlite_version()", [], |row| row.get(0))?;
    let journal_mode = connection.query_row("PRAGMA journal_mode", [], |row| row.get(0))?;
    let user_version = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let schema_version = connection.query_row("PRAGMA schema_version", [], |row| row.get(0))?;
    let data_version = connection.query_row("PRAGMA data_version", [], |row| row.get(0))?;
    let threads_schema: String = connection
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'threads'",
            [],
            |row| row.get(0),
        )
        .context("threads table has no sqlite_master schema entry")?;
    Ok(InventoryManifestSqlite {
        open_mode: String::from("SQLITE_OPEN_READ_ONLY with PRAGMA query_only=ON"),
        sqlite_version,
        journal_mode,
        user_version,
        schema_version,
        data_version,
        database_file: file_manifest(database_path),
        wal_file: file_manifest(&sidecar_path(database_path, "-wal")),
        shm_file: file_manifest(&sidecar_path(database_path, "-shm")),
        threads_schema_sql_sha256: format!("{:x}", Sha256::digest(threads_schema.as_bytes())),
        threads_columns: columns,
    })
}

pub(super) fn tool_manifest() -> eyre::Result<InventoryManifestTool> {
    let executable_path = current_exe().wrap_err("failed to resolve current executable")?;
    Ok(InventoryManifestTool {
        package_name: String::from(env!("CARGO_PKG_NAME")),
        package_version: String::from(env!("CARGO_PKG_VERSION")),
        repository_url: String::from(env!("GIT_REPOSITORY_URL")),
        repository_root: String::from(env!("CARGO_MANIFEST_DIR")),
        revision: String::from(env!("GIT_REVISION_FULL")),
        branch: String::from(env!("GIT_BRANCH")),
        worktree_status: String::from(env!("GIT_WORKTREE_STATUS_ALL")),
        build_timestamp_unix: String::from(env!("BUILD_TIMESTAMP_UNIX")),
        build_target: String::from(env!("BUILD_TARGET")),
        build_profile: String::from(env!("BUILD_PROFILE")),
        rustc_version: String::from(env!("RUSTC_VERSION")),
        executable: file_manifest(&executable_path),
    })
}

fn file_manifest(path: &Path) -> InventoryManifestFile {
    match fs::metadata(path) {
        Ok(metadata) => InventoryManifestFile {
            path: display_path(path),
            exists: true,
            size_bytes: Some(metadata.len()),
            modified_unix_ms: metadata.modified().ok().and_then(system_time_milliseconds),
        },
        Err(_) => InventoryManifestFile {
            path: display_path(path),
            exists: false,
            size_bytes: None,
            modified_unix_ms: None,
        },
    }
}

fn sidecar_path(database_path: &Path, suffix: &str) -> PathBuf {
    PathBuf::from(format!("{}{suffix}", database_path.to_string_lossy()))
}

fn system_time_milliseconds(time: SystemTime) -> Option<i64> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| i64::try_from(duration.as_millis()).ok())
}
