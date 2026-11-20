use super::InventoryRow;
use super::inventory_manifest_sqlite_column::InventoryManifestSqliteColumn;
use super::inventory_paths::cwd_matches;
use super::inventory_query::InventoryQuery;
use super::inventory_query_result::InventoryQueryResult;
use super::inventory_sqlite_row::InventorySqliteRow;
use eyre::Context;
use eyre::bail;
use rusqlite::Connection;
use rusqlite::OpenFlags;
use std::collections::BTreeSet;
use std::path::Path;

const EPOCH_MILLISECONDS_THRESHOLD: i64 = 100_000_000_000;

pub(super) fn open_state_database_read_only(path: &Path) -> eyre::Result<Connection> {
    let connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .wrap_err_with(|| {
        format!(
            "failed to open Codex state database read-only: {}",
            path.display()
        )
    })?;
    connection
        .execute_batch("PRAGMA query_only = ON;")
        .wrap_err("failed to enforce SQLite query-only mode")?;
    Ok(connection)
}

pub(super) fn load_threads_columns(
    connection: &Connection,
) -> eyre::Result<Vec<InventoryManifestSqliteColumn>> {
    let mut statement = connection.prepare("PRAGMA table_info(threads)")?;
    let columns = statement
        .query_map([], |row| {
            Ok(InventoryManifestSqliteColumn {
                ordinal: row.get(0)?,
                name: row.get(1)?,
                declared_type: row.get(2)?,
                not_null: row.get::<_, i64>(3)? != 0,
                primary_key: row.get::<_, i64>(5)? != 0,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if columns.is_empty() {
        bail!("Codex state database has no threads table");
    }
    Ok(columns)
}

pub(super) fn query_inventory(
    connection: &Connection,
    columns: &[InventoryManifestSqliteColumn],
    query: &InventoryQuery<'_>,
) -> eyre::Result<InventoryQueryResult> {
    let column_names = columns
        .iter()
        .map(|column| column.name.as_str())
        .collect::<BTreeSet<_>>();
    for required in ["id", "title", "cwd"] {
        if !column_names.contains(required) {
            bail!("threads table is missing required inventory column {required:?}");
        }
    }
    if ![
        "recency_at_ms",
        "recency_at",
        "updated_at_ms",
        "updated_at",
        "created_at_ms",
        "created_at",
    ]
    .iter()
    .any(|column| column_names.contains(column))
    {
        bail!("threads table has no supported activity timestamp columns");
    }

    let sql = format!(
        "SELECT threads.id, threads.title, threads.cwd, \
         {recency_at_ms} AS recency_at_ms, {recency_at} AS recency_at, \
         {updated_at_ms} AS updated_at_ms, {updated_at} AS updated_at, \
         {created_at_ms} AS created_at_ms, {created_at} AS created_at, \
         {archived} AS archived, {pinned} AS pinned, \
         {agent_role} AS agent_role, {agent_path} AS agent_path, \
         {agent_name} AS agent_name, {model} AS model, \
         {reasoning_effort} AS reasoning_effort, {tokens_used} AS tokens_used, \
         {source} AS source, {thread_source} AS thread_source FROM threads",
        recency_at_ms = optional_column(&column_names, "recency_at_ms", "NULL"),
        recency_at = optional_column(&column_names, "recency_at", "NULL"),
        updated_at_ms = optional_column(&column_names, "updated_at_ms", "NULL"),
        updated_at = optional_column(&column_names, "updated_at", "NULL"),
        created_at_ms = optional_column(&column_names, "created_at_ms", "NULL"),
        created_at = optional_column(&column_names, "created_at", "NULL"),
        archived = optional_column(&column_names, "archived", "0"),
        pinned = optional_column(&column_names, "is_pinned", "0"),
        agent_role = optional_column(&column_names, "agent_role", "NULL"),
        agent_path = optional_column(&column_names, "agent_path", "NULL"),
        agent_name = optional_column(&column_names, "agent_nickname", "NULL"),
        model = optional_column(&column_names, "model", "NULL"),
        reasoning_effort = optional_column(&column_names, "reasoning_effort", "NULL"),
        tokens_used = optional_column(&column_names, "tokens_used", "NULL"),
        source = optional_column(&column_names, "source", "NULL"),
        thread_source = optional_column(&column_names, "thread_source", "NULL"),
    );
    let mut statement = connection.prepare(&sql)?;
    let raw_rows = statement
        .query_map([], |row| {
            Ok(InventorySqliteRow {
                task_id: row.get(0)?,
                title: row.get(1)?,
                cwd: row.get(2)?,
                recency_at_ms: row.get(3)?,
                recency_at: row.get(4)?,
                updated_at_ms: row.get(5)?,
                updated_at: row.get(6)?,
                created_at_ms: row.get(7)?,
                created_at: row.get(8)?,
                archived: row.get::<_, i64>(9)? != 0,
                pinned: row.get::<_, i64>(10)? != 0,
                agent_role: row.get(11)?,
                agent_path: row.get(12)?,
                agent_name: row.get(13)?,
                model: row.get(14)?,
                reasoning_effort: row.get(15)?,
                tokens_used: row.get(16)?,
                source: row.get(17)?,
                thread_source: row.get(18)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut rows = raw_rows
        .into_iter()
        .filter_map(|raw| inventory_row(raw, query))
        .collect::<Vec<_>>();
    rows.sort_by(|left, right| {
        right
            .last_activity_ms
            .cmp(&left.last_activity_ms)
            .then_with(|| left.task_id.cmp(&right.task_id))
    });
    let matched_count = rows.len();
    if let Some(limit) = query.limit {
        rows.truncate(limit);
    }
    let truncated_count = matched_count.saturating_sub(rows.len());
    Ok(InventoryQueryResult {
        rows,
        matched_count,
        truncated_count,
    })
}

fn optional_column(
    columns: &BTreeSet<&str>,
    name: &'static str,
    fallback: &'static str,
) -> &'static str {
    if columns.contains(name) {
        name
    } else {
        fallback
    }
}

fn inventory_row(raw: InventorySqliteRow, query: &InventoryQuery<'_>) -> Option<InventoryRow> {
    if raw.archived && !query.include_archived {
        return None;
    }
    if !cwd_matches(&raw.cwd, query.cwd_under) {
        return None;
    }
    let (last_activity_ms, last_activity_source) = last_activity(&raw)?;
    if last_activity_ms < query.cutoff_ms {
        return None;
    }
    Some(InventoryRow {
        task_id: raw.task_id,
        title: raw.title,
        cwd: raw.cwd,
        last_activity_ms,
        last_activity_source: String::from(last_activity_source),
        archived: raw.archived,
        pinned: raw.pinned,
        agent_role: raw.agent_role,
        agent_path: raw.agent_path,
        agent_name: raw.agent_name,
        model: raw.model,
        reasoning_effort: raw.reasoning_effort,
        tokens_used: raw.tokens_used,
        source: raw.source,
        thread_source: raw.thread_source,
    })
}

fn last_activity(raw: &InventorySqliteRow) -> Option<(i64, &'static str)> {
    [
        (raw.recency_at_ms, "recency_at_ms"),
        (raw.recency_at, "recency_at"),
        (raw.updated_at_ms, "updated_at_ms"),
        (raw.updated_at, "updated_at"),
        (raw.created_at_ms, "created_at_ms"),
        (raw.created_at, "created_at"),
    ]
    .into_iter()
    .filter_map(|(value, source)| normalize_epoch_milliseconds(value).map(|value| (value, source)))
    .max_by_key(|(value, _)| *value)
}

fn normalize_epoch_milliseconds(value: Option<i64>) -> Option<i64> {
    let value = value.filter(|value| *value > 0)?;
    if value < EPOCH_MILLISECONDS_THRESHOLD {
        value.checked_mul(1_000)
    } else {
        Some(value)
    }
}
