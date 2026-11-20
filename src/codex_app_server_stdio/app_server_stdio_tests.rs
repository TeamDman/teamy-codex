use super::super::AppServerTurnFinalStatus;
use super::AppServerStdio;
use std::env::current_dir;
use std::io::BufReader;
use std::io::Cursor;
use std::thread;

#[test]
fn observer_never_answers_another_clients_approval_or_mutates() {
    let input = concat!(
        "{\"id\":90,\"method\":\"item/commandExecution/requestApproval\",\"params\":{}}\n",
        "{\"id\":1,\"result\":{}}\n"
    );
    let mut client = AppServerStdio::new(BufReader::new(Cursor::new(input)), Vec::new());
    client.initialize_observer().unwrap();
    assert!(
        client
            .observe_rpc::<_, super::AppServerEmptyParams>(
                "turn/start",
                super::AppServerEmptyParams {}
            )
            .is_err()
    );
    let output = String::from_utf8(client.writer).unwrap();
    assert!(!output.contains("\"id\":90"));
    assert!(!output.contains("turn/start"));
}

#[test]
fn handshake_and_list_tolerate_notifications_and_deny_server_requests() {
    let input = concat!(
        "{\"method\":\"server/notice\",\"params\":{}}\n",
        "{\"id\":1,\"result\":{\"userAgent\":\"test\"}}\n",
        "{\"id\":99,\"method\":\"item/commandExecution/requestApproval\",\"params\":{}}\n",
        "{\"id\":2,\"result\":{\"data\":[]}}\n"
    );
    let mut client = AppServerStdio::new(BufReader::new(Cursor::new(input)), Vec::new());
    client.initialize().unwrap();
    assert!(
        client
            .list_threads(3, Some("opaque-cursor"))
            .unwrap()
            .data
            .is_empty()
    );
    let output = String::from_utf8(client.writer).unwrap();
    assert!(output.contains("\"method\":\"initialize\""));
    assert!(output.contains("\"method\":\"initialized\""));
    assert!(output.contains("\"method\":\"thread/list\""));
    assert!(output.contains("\"useStateDbOnly\":true"));
    assert!(output.contains("\"appServer\""));
    assert!(output.contains("\"cursor\":\"opaque-cursor\""));
    assert!(output.contains("\"id\":99,\"error\""));
    assert!(output.contains("\"code\":-32601"));
}

#[test]
fn rejects_oversized_and_truncated_messages() {
    let oversized = format!("{}\n", "x".repeat(super::MAX_MESSAGE_BYTES));
    let mut client = AppServerStdio::new(BufReader::new(Cursor::new(oversized)), Vec::new());
    assert!(client.initialize().is_err());

    let mut client = AppServerStdio::new(BufReader::new(Cursor::new("{}")), Vec::new());
    assert!(client.initialize().is_err());
}

#[test]
fn rejects_an_unexpected_response_id() {
    let input = concat!(
        "{\"id\":1,\"result\":{}}\n",
        "{\"id\":19,\"result\":{\"data\":[]}}\n"
    );
    let mut client = AppServerStdio::new(BufReader::new(Cursor::new(input)), Vec::new());
    client.initialize().unwrap();
    let error = client.list_threads(1, None).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("unexpected JSON-RPC response id")
    );
}

#[test]
fn start_turn_drains_events_and_denies_every_server_request() {
    let input = concat!(
        "{\"id\":1,\"result\":{}}\n",
        "{\"id\":2,\"result\":{\"thread\":{\"id\":\"thr_test\",\"sessionId\":\"thr_test\",\"ephemeral\":false}}}\n",
        "{\"method\":\"thread/started\",\"params\":{}}\n",
        "{\"id\":3,\"result\":{\"turn\":{\"id\":\"turn_test\",\"status\":\"inProgress\"}}}\n",
        "{\"id\":90,\"method\":\"item/commandExecution/requestApproval\",\"params\":{\"threadId\":\"thr_test\",\"turnId\":\"turn_test\"}}\n",
        "{\"id\":91,\"method\":\"item/fileChange/requestApproval\",\"params\":{\"threadId\":\"thr_test\",\"turnId\":\"turn_test\"}}\n",
        "{\"id\":92,\"method\":\"item/permissions/requestApproval\",\"params\":{\"threadId\":\"thr_test\",\"turnId\":\"turn_test\"}}\n",
        "{\"id\":93,\"method\":\"mcpServer/elicitation/request\",\"params\":{\"threadId\":\"thr_test\",\"turnId\":\"turn_test\"}}\n",
        "{\"id\":94,\"method\":\"item/tool/call\",\"params\":{}}\n",
        "{\"method\":\"item/completed\",\"params\":{\"threadId\":\"thr_test\",\"turnId\":\"turn_test\",\"item\":{\"type\":\"agentMessage\",\"text\":\"Done\",\"phase\":\"final_answer\"}}}\n",
        "{\"method\":\"turn/completed\",\"params\":{\"threadId\":\"thr_test\",\"turn\":{\"id\":\"turn_test\",\"status\":\"completed\",\"error\":null}}}\n"
    );
    let cwd = current_dir().unwrap();
    let mut client = AppServerStdio::new(BufReader::new(Cursor::new(input)), Vec::new());
    client.initialize().unwrap();
    let thread = client.start_thread(cwd.to_str().unwrap()).unwrap();
    let outcome = client.run_turn(&thread, "Summarize the result").unwrap();
    assert_eq!(outcome.status, AppServerTurnFinalStatus::Completed);
    assert_eq!(outcome.final_message.as_deref(), Some("Done"));
    assert_eq!(outcome.requests_declined, 5);

    let output = String::from_utf8(client.writer).unwrap();
    assert!(output.contains("\"method\":\"thread/start\""));
    assert!(output.contains("\"sandbox\":\"read-only\""));
    assert!(output.contains("\"method\":\"turn/start\""));
    assert!(output.contains("\"type\":\"readOnly\",\"networkAccess\":false"));
    assert!(output.contains("\"id\":90,\"result\":{\"decision\":\"decline\"}"));
    assert!(output.contains("\"id\":91,\"result\":{\"decision\":\"decline\"}"));
    assert!(output.contains("\"id\":92,\"result\":{\"permissions\":{}}"));
    assert!(output.contains("\"id\":93,\"result\":{\"action\":\"decline\""));
    assert!(output.contains("\"id\":94,\"error\":{\"code\":-32601"));
    assert!(!output.contains("\"decision\":\"accept\""));
}

#[test]
fn resume_turn_accepts_early_completion_and_reports_failure() {
    let input = concat!(
        "{\"id\":1,\"result\":{}}\n",
        "{\"id\":2,\"result\":{\"thread\":{\"id\":\"thr_existing\",\"sessionId\":\"thr_existing\",\"ephemeral\":false}}}\n",
        "{\"method\":\"turn/completed\",\"params\":{\"threadId\":\"thr_existing\",\"turn\":{\"id\":\"turn_failed\",\"status\":\"failed\",\"error\":{\"message\":\"simulated failure\"}}}}\n",
        "{\"id\":3,\"result\":{\"turn\":{\"id\":\"turn_failed\",\"status\":\"inProgress\"}}}\n"
    );
    let mut client = AppServerStdio::new(BufReader::new(Cursor::new(input)), Vec::new());
    client.initialize().unwrap();
    let thread = client.resume_thread("thr_existing").unwrap();
    let outcome = client.run_turn(&thread, "Continue").unwrap();
    assert_eq!(outcome.status, AppServerTurnFinalStatus::Failed);
    assert_eq!(outcome.error_message.as_deref(), Some("simulated failure"));
    assert!(
        String::from_utf8(client.writer)
            .unwrap()
            .contains("\"method\":\"thread/resume\"")
    );
}

#[test]
fn rejects_completion_for_a_different_turn() {
    let input = concat!(
        "{\"id\":1,\"result\":{}}\n",
        "{\"id\":2,\"result\":{\"thread\":{\"id\":\"thr_test\",\"ephemeral\":false}}}\n",
        "{\"method\":\"turn/completed\",\"params\":{\"threadId\":\"thr_test\",\"turn\":{\"id\":\"other_turn\",\"status\":\"completed\"}}}\n",
        "{\"id\":3,\"result\":{\"turn\":{\"id\":\"turn_test\",\"status\":\"inProgress\"}}}\n"
    );
    let cwd = current_dir().unwrap();
    let mut client = AppServerStdio::new(BufReader::new(Cursor::new(input)), Vec::new());
    client.initialize().unwrap();
    let thread = client.start_thread(cwd.to_str().unwrap()).unwrap();
    let error = client.run_turn(&thread, "Continue").unwrap_err();
    assert!(error.to_string().contains("different turn"));
}

#[test]
fn turn_start_response_is_not_completion() {
    let input = concat!(
        "{\"id\":1,\"result\":{}}\n",
        "{\"id\":2,\"result\":{\"thread\":{\"id\":\"thr_test\",\"ephemeral\":false}}}\n",
        "{\"id\":3,\"result\":{\"turn\":{\"id\":\"turn_test\",\"status\":\"inProgress\"}}}\n"
    );
    let cwd = current_dir().unwrap();
    let mut client = AppServerStdio::new(BufReader::new(Cursor::new(input)), Vec::new());
    client.initialize().unwrap();
    let thread = client.start_thread(cwd.to_str().unwrap()).unwrap();
    let error = client.run_turn(&thread, "Continue").unwrap_err();
    assert!(error.to_string().contains("closed stdout"));
}

#[test]
fn interrupted_turn_has_terminal_status_without_failure_error() {
    let input = concat!(
        "{\"id\":1,\"result\":{}}\n",
        "{\"id\":2,\"result\":{\"thread\":{\"id\":\"thr_test\",\"ephemeral\":false}}}\n",
        "{\"id\":3,\"result\":{\"turn\":{\"id\":\"turn_test\",\"status\":\"inProgress\"}}}\n",
        "{\"method\":\"turn/completed\",\"params\":{\"threadId\":\"thr_test\",\"turn\":{\"id\":\"turn_test\",\"status\":\"interrupted\"}}}\n"
    );
    let cwd = current_dir().unwrap();
    let mut client = AppServerStdio::new(BufReader::new(Cursor::new(input)), Vec::new());
    client.initialize().unwrap();
    let thread = client.start_thread(cwd.to_str().unwrap()).unwrap();
    let outcome = client.run_turn(&thread, "Continue").unwrap();
    assert_eq!(outcome.status, AppServerTurnFinalStatus::Interrupted);
    assert!(outcome.error_message.is_none());
}

#[test]
#[ignore = "requires a locally installed Codex executable; does not create a thread"]
fn installed_app_server_handshake_and_read_only_list() {
    use std::process::Command;
    use std::process::Stdio;
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::sync::mpsc;
    use std::time::Duration;

    let mut child = Command::new("codex")
        .args(["app-server", "--stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("launch codex app-server");
    let stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let child = Arc::new(Mutex::new(child));
    let (sender, receiver) = mpsc::channel();
    let worker = thread::spawn(move || {
        let mut client = AppServerStdio::new(BufReader::new(stdout), stdin);
        let result = client
            .initialize()
            .and_then(|()| client.list_threads(1, None));
        let _ = sender.send(result);
    });
    let result = receiver.recv_timeout(Duration::from_secs(15));
    let mut child = child.lock().unwrap();
    let _ = child.kill();
    let _ = child.wait();
    drop(child);
    worker.join().unwrap();
    let output = result
        .expect("app-server did not answer within 15 seconds")
        .unwrap();
    assert!(output.data.len() <= 1, "unexpected list result: {output:?}");
}
