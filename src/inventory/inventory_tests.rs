use super::inventory_fixture_task::InventoryFixtureTask;
use super::inventory_manifest_metadata::semantic_rows_sha256;
use super::inventory_paths::display_path;
use super::inventory_paths::normalize_cwd_filters;
use super::inventory_query::InventoryQuery;
use super::inventory_sqlite::load_threads_columns;
use super::inventory_sqlite::query_inventory;
use super::write_inventory_manifest::write_manifest_atomic;
use rusqlite::Connection;
use rusqlite::params;
use std::env::temp_dir;
use std::fs;
use std::path::PathBuf;
use std::process;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

const CUTOFF_MS: i64 = 1_700_000_000_000;

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one fixture demonstrates all interacting inventory filters and audit fields"
)]
fn inventory_applies_boundaries_normalization_filters_metadata_order_and_limit() {
    let connection = fixture_connection();
    let root = temp_dir().join("teamy-codex-inventory-fixture");
    let other_root = temp_dir().join("teamy-codex-inventory-other");
    let outside = PathBuf::from(format!("{}-outside", root.to_string_lossy()));
    insert_fixture(
        &connection,
        &InventoryFixtureTask {
            id: "boundary",
            cwd: &root.join("boundary"),
            recency_at_ms: None,
            updated_at_ms: None,
            updated_at: Some(CUTOFF_MS / 1_000),
            archived: false,
            pinned: true,
        },
    );
    insert_fixture(
        &connection,
        &InventoryFixtureTask {
            id: "before",
            cwd: &root.join("before"),
            recency_at_ms: Some(CUTOFF_MS - 1),
            updated_at_ms: None,
            updated_at: None,
            archived: false,
            pinned: false,
        },
    );
    for id in ["tie-a", "tie-b"] {
        insert_fixture(
            &connection,
            &InventoryFixtureTask {
                id,
                cwd: &root.join(id),
                recency_at_ms: Some(CUTOFF_MS + 2_000),
                updated_at_ms: None,
                updated_at: None,
                archived: false,
                pinned: false,
            },
        );
    }
    insert_fixture(
        &connection,
        &InventoryFixtureTask {
            id: "max-normalized",
            cwd: &other_root.join("max"),
            recency_at_ms: Some(CUTOFF_MS + 500),
            updated_at_ms: None,
            updated_at: Some(CUTOFF_MS / 1_000 + 4),
            archived: false,
            pinned: false,
        },
    );
    insert_fixture(
        &connection,
        &InventoryFixtureTask {
            id: "prefix-is-not-under",
            cwd: &outside,
            recency_at_ms: Some(CUTOFF_MS + 9_000),
            updated_at_ms: None,
            updated_at: None,
            archived: false,
            pinned: false,
        },
    );
    insert_fixture(
        &connection,
        &InventoryFixtureTask {
            id: "archived",
            cwd: &root.join("archived"),
            recency_at_ms: Some(CUTOFF_MS + 3_000),
            updated_at_ms: None,
            updated_at: None,
            archived: true,
            pinned: true,
        },
    );

    let filters = normalize_cwd_filters(&[display_path(&root), display_path(&other_root)])
        .expect("fixture filters should normalize");
    let columns = load_threads_columns(&connection).expect("fixture schema should load");
    let result = query_inventory(
        &connection,
        &columns,
        &InventoryQuery {
            cutoff_ms: CUTOFF_MS,
            cwd_under: &filters,
            include_archived: false,
            limit: None,
        },
    )
    .expect("fixture inventory should query");

    assert_eq!(
        result
            .rows
            .iter()
            .map(|row| row.task_id.as_str())
            .collect::<Vec<_>>(),
        ["max-normalized", "tie-a", "tie-b", "boundary"]
    );
    let boundary = result
        .rows
        .iter()
        .find(|row| row.task_id == "boundary")
        .expect("cutoff boundary should be inclusive");
    assert_eq!(boundary.last_activity_ms, CUTOFF_MS);
    assert_eq!(boundary.last_activity_source, "updated_at");
    assert!(boundary.pinned);
    assert_eq!(boundary.agent_role.as_deref(), Some("worker"));
    assert_eq!(boundary.agent_path.as_deref(), Some("/root/worker"));
    assert_eq!(boundary.agent_name.as_deref(), Some("Fixture Agent"));

    let with_archived = query_inventory(
        &connection,
        &columns,
        &InventoryQuery {
            cutoff_ms: CUTOFF_MS,
            cwd_under: &filters,
            include_archived: true,
            limit: Some(2),
        },
    )
    .expect("archived fixture inventory should query");
    assert_eq!(with_archived.matched_count, 5);
    assert_eq!(with_archived.rows.len(), 2);
    assert_eq!(with_archived.truncated_count, 3);
    assert_eq!(with_archived.rows[0].task_id, "max-normalized");
    assert_eq!(with_archived.rows[1].task_id, "archived");
    assert!(with_archived.rows[1].archived);
    assert!(with_archived.rows[1].pinned);
}

#[test]
fn unchanged_inventory_runs_have_the_same_semantic_row_digest() {
    let connection = fixture_connection();
    let root = temp_dir().join("teamy-codex-inventory-digest");
    insert_fixture(
        &connection,
        &InventoryFixtureTask {
            id: "stable",
            cwd: &root,
            recency_at_ms: Some(CUTOFF_MS),
            updated_at_ms: None,
            updated_at: None,
            archived: false,
            pinned: false,
        },
    );
    let filters =
        normalize_cwd_filters(&[display_path(&root)]).expect("fixture filter should normalize");
    let columns = load_threads_columns(&connection).expect("fixture schema should load");
    let query = InventoryQuery {
        cutoff_ms: CUTOFF_MS,
        cwd_under: &filters,
        include_archived: false,
        limit: None,
    };
    let first =
        query_inventory(&connection, &columns, &query).expect("first inventory should query");
    let second =
        query_inventory(&connection, &columns, &query).expect("second inventory should query");
    assert_eq!(
        semantic_rows_sha256(&first.rows).expect("first digest should hash"),
        semantic_rows_sha256(&second.rows).expect("second digest should hash")
    );
}

#[test]
fn atomic_manifest_refuses_and_then_explicitly_replaces() {
    let root = temp_dir().join(format!(
        "teamy-codex-inventory-manifest-test-{}-{}",
        process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("fixture clock should follow Unix epoch")
            .as_nanos()
    ));
    let path = root.join("manifest.json");
    write_manifest_atomic(&path, b"first", false).expect("first manifest should install");
    let refusal = write_manifest_atomic(&path, b"forbidden", false);
    assert_eq!(
        fs::read(&path).expect("refused manifest should remain readable"),
        b"first"
    );
    let error = refusal.expect_err("second manifest should be refused without overwrite");
    assert!(error.to_string().contains("already exists"));

    write_manifest_atomic(&path, b"replacement", true)
        .expect("explicit manifest replacement should install atomically");
    assert_eq!(
        fs::read(&path).expect("replacement manifest should be readable"),
        b"replacement"
    );
    fs::remove_dir_all(&root).expect("manifest fixture should be removable");
}

fn fixture_connection() -> Connection {
    let connection = Connection::open_in_memory().expect("in-memory SQLite should open");
    connection
        .execute_batch(
            "CREATE TABLE threads (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                cwd TEXT NOT NULL,
                recency_at_ms INTEGER,
                recency_at INTEGER,
                updated_at_ms INTEGER,
                updated_at INTEGER,
                created_at_ms INTEGER,
                created_at INTEGER,
                archived INTEGER NOT NULL,
                is_pinned INTEGER NOT NULL,
                agent_role TEXT,
                agent_path TEXT,
                agent_nickname TEXT,
                model TEXT,
                reasoning_effort TEXT,
                tokens_used INTEGER,
                source TEXT,
                thread_source TEXT
            );",
        )
        .expect("fixture schema should be created");
    connection
}

fn insert_fixture(connection: &Connection, task: &InventoryFixtureTask<'_>) {
    connection
        .execute(
            "INSERT INTO threads (
                id, title, cwd, recency_at_ms, recency_at, updated_at_ms,
                updated_at, created_at_ms, created_at, archived, is_pinned,
                agent_role, agent_path, agent_nickname, model,
                reasoning_effort, tokens_used, source, thread_source
            ) VALUES (
                ?1, ?2, ?3, ?4, 0, ?5, ?6, 0, 0, ?7, ?8,
                'worker', '/root/worker', 'Fixture Agent', 'fixture-model',
                'medium', 42, 'fixture', 'fixture-thread'
            )",
            params![
                task.id,
                format!("{} title", task.id),
                display_path(task.cwd),
                task.recency_at_ms,
                task.updated_at_ms,
                task.updated_at,
                i64::from(task.archived),
                i64::from(task.pinned),
            ],
        )
        .expect("fixture task should insert");
}
