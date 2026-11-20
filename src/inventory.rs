mod inventory_cwd_filter;
#[cfg(test)]
mod inventory_fixture_task;
mod inventory_manifest;
mod inventory_manifest_counts;
mod inventory_manifest_cwd_filter;
mod inventory_manifest_file;
mod inventory_manifest_metadata;
mod inventory_manifest_query;
mod inventory_manifest_rows;
mod inventory_manifest_sqlite;
mod inventory_manifest_sqlite_column;
mod inventory_manifest_tool;
mod inventory_paths;
mod inventory_query;
mod inventory_query_result;
mod inventory_request;
mod inventory_row;
mod inventory_sqlite;
mod inventory_sqlite_row;
#[cfg(test)]
mod inventory_tests;
mod write_inventory_manifest;

use chrono::DateTime;
use chrono::Utc;
use eyre::Context;
use eyre::ContextCompat;
use eyre::bail;
use inventory_cwd_filter::InventoryCwdFilter;
use inventory_manifest::InventoryManifest;
use inventory_manifest_counts::InventoryManifestCounts;
use inventory_manifest_cwd_filter::InventoryManifestCwdFilter;
use inventory_manifest_file::InventoryManifestFile;
use inventory_manifest_metadata::semantic_rows_sha256;
use inventory_manifest_metadata::sqlite_manifest;
use inventory_manifest_metadata::tool_manifest;
use inventory_manifest_query::InventoryManifestQuery;
use inventory_manifest_rows::InventoryManifestRows;
use inventory_manifest_sqlite::InventoryManifestSqlite;
use inventory_manifest_sqlite_column::InventoryManifestSqliteColumn;
use inventory_manifest_tool::InventoryManifestTool;
use inventory_paths::absolute_path;
use inventory_paths::normalize_cwd_filters;
use inventory_query::InventoryQuery;
pub use inventory_request::InventoryRequest;
pub use inventory_row::InventoryRow;
use inventory_sqlite::load_threads_columns;
use inventory_sqlite::open_state_database_read_only;
use inventory_sqlite::query_inventory;
use std::path::Path;
use write_inventory_manifest::write_manifest_atomic;

const INVENTORY_MANIFEST_VERSION: u32 = 1;
const LAST_ACTIVITY_SEMANTICS: &str = "maximum normalized nonzero value across recency_at_ms, recency_at, updated_at_ms, updated_at, created_at_ms, and created_at; values below 100000000000 are interpreted as Unix seconds and multiplied by 1000";
const INVENTORY_ORDERING: &str = "last_activity_ms descending, then task_id ascending";
const CANONICAL_ROWS_FORMAT: &str =
    "UTF-8 facet-json compact JSON array in declared field order after inventory ordering";

/// Capture a bounded, read-only task inventory and atomically write its audit manifest.
///
/// # Errors
///
/// Returns an error when arguments are invalid, the `SQLite` state cannot be read,
/// canonical rows cannot be hashed, or the manifest cannot be installed atomically.
pub fn capture_inventory(
    codex_home: &Path,
    request: &InventoryRequest,
) -> eyre::Result<Vec<InventoryRow>> {
    if request.active_since.trim().is_empty() {
        bail!("--active-since must not be empty");
    }
    if request.limit == Some(0) {
        bail!("--limit must be greater than zero when specified");
    }

    let manifest_path = absolute_path(&request.manifest_path)?;
    if manifest_path.exists() && !request.overwrite_manifest {
        bail!(
            "manifest {} already exists; pass --overwrite-manifest to replace it atomically",
            manifest_path.display()
        );
    }

    let active_since_duration = humantime::parse_duration(&request.active_since)
        .wrap_err_with(|| format!("invalid --active-since duration {:?}", request.active_since))?;
    let active_since_duration_ms = i64::try_from(active_since_duration.as_millis())
        .wrap_err("--active-since duration is too large")?;
    if active_since_duration_ms == 0 {
        bail!("--active-since must be at least one millisecond");
    }
    let generated_at_ms = Utc::now().timestamp_millis();
    let cutoff_ms = generated_at_ms
        .checked_sub(active_since_duration_ms)
        .context("--active-since produces a cutoff outside the supported timestamp range")?;
    let generated_at = DateTime::<Utc>::from_timestamp_millis(generated_at_ms)
        .context("capture timestamp is outside the supported range")?
        .to_rfc3339();
    let cwd_under = normalize_cwd_filters(&request.cwd_under)?;

    let database_path = codex_home.join("state_5.sqlite");
    let connection = open_state_database_read_only(&database_path)?;
    let columns = load_threads_columns(&connection)?;
    let query_result = query_inventory(
        &connection,
        &columns,
        &InventoryQuery {
            cutoff_ms,
            cwd_under: &cwd_under,
            include_archived: request.include_archived,
            limit: request.limit,
        },
    )?;
    let rows_sha256 = semantic_rows_sha256(&query_result.rows)?;
    let manifest = InventoryManifest {
        format_version: INVENTORY_MANIFEST_VERSION,
        kind: String::from("teamy-codex-thread-inventory"),
        generated_at,
        generated_at_ms,
        query: InventoryManifestQuery {
            active_since: request.active_since.clone(),
            active_since_source: String::from("command-line:--active-since"),
            active_since_duration_ms,
            cutoff_ms,
            cutoff_source: String::from(
                "generated_at_ms minus parsed command-line:--active-since duration",
            ),
            cutoff_inclusive: true,
            cwd_under: cwd_under
                .iter()
                .map(|filter| InventoryManifestCwdFilter {
                    input: filter.input.clone(),
                    normalized: filter.normalized.clone(),
                    source: String::from("command-line:--cwd-under"),
                })
                .collect(),
            cwd_under_semantics: String::from(
                "logical OR of lexical path-component containment; ASCII case-insensitive on Windows",
            ),
            include_archived: request.include_archived,
            include_archived_source: if request.include_archived {
                String::from("command-line:--include-archived")
            } else {
                String::from("default:false")
            },
            limit: request.limit.map(|limit| limit as u64),
            limit_source: if request.limit.is_some() {
                String::from("command-line:--limit")
            } else {
                String::from("default:none")
            },
            last_activity_semantics: String::from(LAST_ACTIVITY_SEMANTICS),
            ordering: String::from(INVENTORY_ORDERING),
        },
        sqlite: sqlite_manifest(&connection, &database_path, columns)?,
        counts: InventoryManifestCounts {
            matched: query_result.matched_count as u64,
            returned: query_result.rows.len() as u64,
            truncated: query_result.truncated_count as u64,
        },
        rows: InventoryManifestRows {
            canonicalization: String::from(CANONICAL_ROWS_FORMAT),
            sha256: rows_sha256,
        },
        tool: tool_manifest()?,
    };
    let manifest_bytes = facet_json::to_vec_pretty(&manifest)
        .wrap_err("failed to serialize thread inventory manifest")?;
    write_manifest_atomic(&manifest_path, &manifest_bytes, request.overwrite_manifest)?;
    Ok(query_result.rows)
}
