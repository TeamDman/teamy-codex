use super::BACKUP_MANIFEST_FILE;
use super::BackupDirectoryPath;
use super::BackupManifest;
use super::run_backup;
use crate::backup::BackupSessionMetadata;
use crate::backup::status;
use rusqlite::Connection;
use std::env::temp_dir;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::id;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;
use teamy_cancellation::CancellationToken;

fn create_source_fixture(source: &Path) -> PathBuf {
    let rollout = source
        .join("sessions")
        .join("2026")
        .join("01")
        .join("rollout.jsonl");
    fs::create_dir_all(rollout.parent().expect("rollout should have a parent"))
        .expect("source directories should be created");
    fs::write(&rollout, b"first rollout\n").expect("rollout should be written");
    let second_rollout = rollout.with_file_name("second-rollout.jsonl");
    fs::write(&second_rollout, b"second rollout\n").expect("second rollout should be written");
    let database = source.join("state_5.sqlite");
    let connection = Connection::open(&database).expect("state database should be created");
    connection
        .execute_batch(
            "create table threads (
                id text not null,
                title text not null,
                cwd text not null,
                created_at_ms integer,
                updated_at_ms integer,
                recency_at_ms integer not null,
                archived integer not null,
                tokens_used integer not null,
                source text not null,
                thread_source text,
                model text,
                reasoning_effort text,
                rollout_path text not null,
                updated_at integer
            );",
        )
        .expect("state schema should be created");
    connection
        .execute(
            "insert into threads values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            rusqlite::params![
                "session-123",
                "Example session",
                "C:\\work",
                1_i64,
                2_i64,
                3_i64,
                0_i64,
                4_i64,
                "cli",
                Option::<String>::None,
                Some("model"),
                Some("medium"),
                rollout.to_string_lossy(),
                2_i64,
            ],
        )
        .expect("thread should be inserted");
    connection
        .execute(
            "insert into threads values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            rusqlite::params![
                "session-456",
                "Second session",
                "C:\\work",
                1_i64,
                2_i64,
                3_i64,
                1_i64,
                4_i64,
                "cli",
                Option::<String>::None,
                Some("model"),
                Some("medium"),
                second_rollout.to_string_lossy(),
                2_i64,
            ],
        )
        .expect("second thread should be inserted");
    rollout
}

fn test_root() -> PathBuf {
    temp_dir().join(format!(
        "teamy-codex-normalized-backup-test-{}-{}",
        id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time should be after the Unix epoch")
            .as_nanos()
    ))
}

#[test]
fn parallel_normalized_backup_is_incremental_and_resumable() {
    let root = test_root();
    let source = root.join("source");
    let destination = root.join("destination");
    let config_path = root.join("config").join("backup.json");
    let (fallback, configured) = BackupDirectoryPath::load(&config_path).unwrap();
    assert!(!configured);
    assert!(fallback.as_ref().is_absolute());
    let backup_directory = BackupDirectoryPath::resolve(&destination).unwrap();
    backup_directory.save(&config_path).unwrap();
    assert_eq!(
        BackupDirectoryPath::load(&config_path).unwrap(),
        (backup_directory.clone(), true)
    );
    let rollout = create_source_fixture(&source);
    let cancellation_token = CancellationToken::new();

    let first = cancellation_token
        .with_scope(|cancellation| run_backup(&source, &backup_directory, &cancellation, 2))
        .expect("first backup should succeed");
    assert_eq!(first.parallel_jobs, 2);
    assert_eq!(first.sessions_copied, 2);
    assert!(
        destination
            .join("sessions/session-123/metadata.json")
            .is_file()
    );
    assert!(
        destination
            .join("sessions/session-123/rollout.jsonl")
            .is_file()
    );
    assert!(
        destination
            .join("sessions/session-456/rollout.jsonl")
            .is_file()
    );

    fs::remove_file(destination.join(BACKUP_MANIFEST_FILE))
        .expect("completed manifest should be removable for resume simulation");
    let checkpoint_status = status(&source, &backup_directory, &config_path)
        .expect("per-session checkpoint should support status without a final manifest");
    assert_eq!(checkpoint_status.pending_sessions, 0);

    let second = cancellation_token
        .with_scope(|cancellation| run_backup(&source, &backup_directory, &cancellation, 2))
        .expect("backup should resume from the per-session checkpoint");
    assert_eq!(second.sessions_copied, 0);
    assert_eq!(second.sessions_skipped, 2);
    assert_eq!(second.bytes_copied, 0);

    fs::write(&rollout, b"changed rollout\n").expect("changed rollout should be written");
    let third = cancellation_token
        .with_scope(|cancellation| run_backup(&source, &backup_directory, &cancellation, 2))
        .expect("changed backup should succeed");
    assert_eq!(third.sessions_copied, 1);
    assert_eq!(third.sessions_skipped, 1);
    assert_eq!(
        fs::read_to_string(destination.join("sessions/session-123/rollout.jsonl"))
            .expect("backup rollout should be readable"),
        "changed rollout\n"
    );

    fs::remove_dir_all(&root).expect("test directory should be removable");
}

#[test]
fn backup_fills_in_an_archived_session_with_a_compressed_rollout() {
    let root = test_root();
    let source = root.join("source");
    let destination = root.join("destination");
    let config_path = root.join("config/backup.json");
    let backup_directory = BackupDirectoryPath::resolve(&destination).unwrap();
    let plain = create_source_fixture(&source).with_file_name("second-rollout.jsonl");
    fs::remove_file(&plain).unwrap();
    let token = CancellationToken::new();
    let backup = || token.with_scope(|scope| run_backup(&source, &backup_directory, &scope, 2));

    backup().unwrap();
    let session = destination.join("sessions/session-456");
    let read_metadata = || {
        let metadata = fs::read_to_string(session.join("metadata.json")).unwrap();
        facet_json::from_str::<BackupSessionMetadata>(&metadata).unwrap()
    };
    assert_eq!(read_metadata().rollout_file, None);

    // A Zstandard frame containing a single JSONL message.
    let compressed = b"\x28\xb5\x2f\xfd\x20\x2a\x51\x01\x00\
        {\"role\":\"user\",\"text\":\"archived message\"}\n";
    let archive = plain.with_extension("jsonl.zst");
    fs::write(&archive, compressed).unwrap();

    let pending = status(&source, &backup_directory, &config_path).unwrap();
    assert_eq!(pending.pending_sessions, 1);
    assert_eq!(backup().unwrap().sessions_copied, 1);
    assert_eq!(
        fs::read(session.join("rollout.jsonl.zst")).unwrap(),
        compressed
    );
    let metadata = read_metadata();
    assert!(metadata.archived);
    assert_eq!(metadata.rollout_file.as_deref(), Some("rollout.jsonl.zst"));
    let manifest = BackupManifest::load(&destination.join(BACKUP_MANIFEST_FILE))
        .unwrap()
        .unwrap();
    let rollout = manifest.sessions["session-456"].rollout.as_ref().unwrap();
    assert_eq!(
        metadata.rollout_source_signature,
        Some(rollout.signature.clone())
    );
    assert_eq!(backup().unwrap().sessions_copied, 0);

    let connection = Connection::open(source.join("state_5.sqlite")).unwrap();
    connection
        .execute(
            "update threads set rollout_path = ?1 where id = 'session-456'",
            [archive.to_string_lossy()],
        )
        .unwrap();
    drop(connection);
    assert_eq!(backup().unwrap().sessions_copied, 0);

    fs::remove_dir_all(&root).unwrap();
}
