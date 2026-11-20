use super::*;
use std::fmt::Write as _;
use std::io::BufReader;
use std::io::Cursor;

#[test]
fn lifecycle_is_explicit_and_never_uses_recency() {
    for (kind, expected) in [
        ("idle", "idle"),
        ("notLoaded", "unknown"),
        ("systemError", "system_error"),
        ("completed", "unknown"),
        ("active", "running"),
    ] {
        let status = ThreadRuntimeStatus {
            kind: kind.into(),
            active_flags: None,
        };
        assert_eq!(project_status(Some(&status), false), expected);
        assert_eq!(project_status(Some(&status), true), "unknown");
    }
    let status = ThreadRuntimeStatus {
        kind: "active".into(),
        active_flags: Some(vec!["waitingOnApproval".into()]),
    };
    assert_eq!(project_status(Some(&status), false), "waiting_approval");
    assert!(is_active("waiting_approval"));
    assert!(!is_active("unknown"));
    assert!(!is_active("idle"));
}

#[test]
fn commands_fail_closed_for_secrets_and_scripts() {
    for input in [
        "cargo test --token secret",
        "git diff https://user:password@host",
        "pwsh -c '$env:KEY=secret'",
        "curl -H 'Authorization: Bearer secret'",
        "SECRET=secret cargo test",
        "cargo test;secret",
        "cargo\x1b[2J secret",
    ] {
        let display = safe_command(input);
        assert!(!display.contains("secret"));
        assert!(!display.contains("password"));
        assert!(!display.contains('\x1b'));
        assert!(display.len() < 100);
    }
    assert_eq!(
        safe_command("cargo test --all-features"),
        "cargo test [arguments redacted]"
    );
}

#[test]
fn task_sources_filtering_latest_order_and_partial_coverage() {
    let input = concat!(
        "{\"id\":1,\"result\":{\"data\":[{\"id\":\"task\",\"name\":\"Hidden task\",\"status\":{\"type\":\"active\",\"activeFlags\":[]},\"updatedAt\":10},{\"id\":\"unknown\",\"status\":{\"type\":\"notLoaded\"},\"updatedAt\":999},{\"id\":\"idle\",\"status\":{\"type\":\"idle\"}}]}}\n",
        "{\"id\":2,\"result\":{\"data\":[]}}\n",
        "{\"id\":3,\"result\":{\"data\": [{\"status\":\"completed\"}]}}\n",
        "{\"id\":4,\"result\":{\"data\":[{\"item\":{\"type\":\"agentMessage\",\"id\":\"message\"}},{\"item\":{\"type\":\"commandExecution\",\"id\":\"new\",\"command\":\"cargo test --token secret\",\"status\":\"inProgress\"},\"startedAtMs\":1},{\"item\":{\"type\":\"commandExecution\",\"id\":\"old\",\"command\":\"git status\"},\"startedAtMs\":999}]}}\n"
    );
    let mut client = AppServerStdio::new(BufReader::new(Cursor::new(input)), Vec::new());
    let report = inspect(
        &mut client,
        &ActiveThreadsRequest {
            active_only: true,
            limit: None,
            isolated: false,
            archive_filter: ActiveThreadsArchiveFilter::NonArchived,
        },
    )
    .unwrap();
    assert_eq!(report.data.len(), 1);
    assert_eq!(report.data[0].id, "task");
    assert_eq!(report.data[0].status, "running");
    assert_eq!(
        report.data[0].latest_turn_status.as_deref(),
        Some("completed")
    );
    assert_eq!(report.data[0].latest_command.as_ref().unwrap().id, "new");
    assert_eq!(report.coverage.unknown_threads, 1);
    assert!(!report.coverage.complete);
}

#[test]
fn loaded_task_absent_from_sidebar_is_included() {
    let input = concat!(
        "{\"id\":1,\"result\":{\"data\":[]}}\n",
        "{\"id\":2,\"result\":{\"data\":[\"hidden\"]}}\n",
        "{\"id\":3,\"result\":{\"thread\":{\"id\":\"hidden\",\"name\":\"Task\",\"status\":{\"type\":\"active\",\"activeFlags\":[\"waitingOnUserInput\"]}}}}\n",
        "{\"id\":4,\"result\":{\"data\":[{\"status\":\"inProgress\"}]}}\n",
        "{\"id\":5,\"error\":{\"code\":-32601,\"message\":\"secret server error\"}}\n"
    );
    let mut client = AppServerStdio::new(BufReader::new(Cursor::new(input)), Vec::new());
    let report = inspect(
        &mut client,
        &ActiveThreadsRequest {
            active_only: true,
            limit: None,
            isolated: false,
            archive_filter: ActiveThreadsArchiveFilter::NonArchived,
        },
    )
    .unwrap();
    assert_eq!(report.data[0].id, "hidden");
    assert_eq!(report.data[0].status, "waiting_input");
    assert_eq!(
        report.data[0].latest_turn_status.as_deref(),
        Some("inProgress")
    );
    assert!(report.data[0].latest_command.is_none());
    let json = facet_json::to_string(&report).unwrap();
    assert!(json.contains("\"coverage\":{"), "{json}");
    assert!(json.contains("\"latest_command\":"), "{json}");
    assert!(!json.contains("secret"));
}

#[test]
fn disconnected_is_not_idle_and_wide_text_is_clipped() {
    let report = ActiveThreadsReport::disconnected(false);
    assert!(!report.coverage.complete);
    assert_eq!(report.coverage.connection, "disconnected");
    assert!(report.data.is_empty());
    assert_eq!(clean_text("界界界", 4), "界界");
    assert!(!clean_text("a\x1b[2J\nb", 20).contains('\x1b'));
}

#[test]
fn descending_history_paginates_and_caps_without_guessing() {
    let input = concat!(
        "{\"id\":1,\"result\":{\"data\":[],\"nextCursor\":\"next\"}}\n",
        "{\"id\":2,\"result\":{\"data\":[{\"item\":{\"type\":\"commandExecution\",\"id\":\"latest\",\"command\":\"git status\"}}]}}\n"
    );
    let mut client = AppServerStdio::new(BufReader::new(Cursor::new(input)), Vec::new());
    assert_eq!(
        latest_command(&mut client, "task").unwrap().0.unwrap().id,
        "latest"
    );

    let mut input = String::new();
    for id in 1..=4 {
        writeln!(
            input,
            "{{\"id\":{id},\"result\":{{\"data\":[],\"nextCursor\":\"page{id}\"}}}}"
        )
        .unwrap();
    }
    let mut client = AppServerStdio::new(BufReader::new(Cursor::new(input)), Vec::new());
    let (command, availability) = latest_command(&mut client, "task").unwrap();
    assert!(command.is_none());
    assert!(availability.contains("capped"));
}
