use super::AppServerThreadTarget;
use super::list_threads_owned;
use super::run_turn_owned;
use crate::codex_app_server_stdio::AppServerTurnFinalStatus;
use std::env::current_dir;
use std::process::Command;
use std::thread::sleep;
use std::thread::spawn;
use std::time::Duration;
use std::time::Instant;
use teamy_cancellation::CancellationToken;

fn fake_server(script: &str) -> Command {
    let mut command = Command::new("powershell");
    command.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    command
}

#[test]
fn owns_fake_server_and_projects_list_page() {
    let mut command = fake_server(
        "$null = [Console]::In.ReadLine(); [Console]::Out.WriteLine('{\"id\":1,\"result\":{}}'); \
         $null = [Console]::In.ReadLine(); $null = [Console]::In.ReadLine(); \
         [Console]::Out.WriteLine('{\"id\":2,\"result\":{\"data\":[{\"id\":\"thr_test\",\"name\":\"Test\",\"createdAt\":42}],\"nextCursor\":\"more\"}}'); \
         [Console]::In.ReadToEnd() | Out-Null",
    );
    let page = CancellationToken::new()
        .with_scope(|cancellation| list_threads_owned(&mut command, 1, None, &cancellation))
        .unwrap();
    assert_eq!(page.data.len(), 1);
    assert_eq!(page.data[0].id, "thr_test");
    assert_eq!(page.data[0].name.as_deref(), Some("Test"));
    assert_eq!(page.next_cursor.as_deref(), Some("more"));
}

#[test]
fn cancellation_terminates_blocked_child() {
    let mut command = fake_server("$null = [Console]::In.ReadLine(); Start-Sleep -Seconds 30");
    let cancellation_token = CancellationToken::new();
    let cancel_from_thread = cancellation_token.clone();
    let cancel_worker = spawn(move || {
        sleep(Duration::from_millis(500));
        cancel_from_thread.request_cancel("test cancellation");
    });
    let started = Instant::now();
    let result = cancellation_token
        .with_scope(|cancellation| list_threads_owned(&mut command, 1, None, &cancellation));
    cancel_worker.join().unwrap();
    let _error = result.expect_err("cancelled fake server must stop");
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn owns_fake_server_through_turn_completion() {
    let mut command = fake_server(
        "$null = [Console]::In.ReadLine(); [Console]::Out.WriteLine('{\"id\":1,\"result\":{}}'); \
         $null = [Console]::In.ReadLine(); $null = [Console]::In.ReadLine(); \
         [Console]::Out.WriteLine('{\"id\":2,\"result\":{\"thread\":{\"id\":\"thr_fake\",\"ephemeral\":false}}}'); \
         $null = [Console]::In.ReadLine(); \
         [Console]::Out.WriteLine('{\"id\":3,\"result\":{\"turn\":{\"id\":\"turn_fake\",\"status\":\"inProgress\"}}}'); \
         [Console]::Out.WriteLine('{\"method\":\"turn/completed\",\"params\":{\"threadId\":\"thr_fake\",\"turn\":{\"id\":\"turn_fake\",\"status\":\"completed\"}}}'); \
         [Console]::In.ReadToEnd() | Out-Null",
    );
    let cwd = current_dir().unwrap();
    let outcome = CancellationToken::new()
        .with_scope(|cancellation| {
            run_turn_owned(
                &mut command,
                AppServerThreadTarget::Start {
                    cwd: cwd.to_str().unwrap().to_owned(),
                },
                "Describe the fixture".to_owned(),
                &cancellation,
            )
        })
        .unwrap();
    assert_eq!(outcome.thread_id, "thr_fake");
    assert_eq!(outcome.status, AppServerTurnFinalStatus::Completed);
}

#[test]
fn cancellation_interrupts_known_turn_and_returns_terminal_status() {
    let mut command = fake_server(
        "$null = [Console]::In.ReadLine(); [Console]::Out.WriteLine('{\"id\":1,\"result\":{}}'); \
         $null = [Console]::In.ReadLine(); $null = [Console]::In.ReadLine(); \
         [Console]::Out.WriteLine('{\"id\":2,\"result\":{\"thread\":{\"id\":\"thr_fake\",\"ephemeral\":false}}}'); \
         $null = [Console]::In.ReadLine(); \
         [Console]::Out.WriteLine('{\"id\":3,\"result\":{\"turn\":{\"id\":\"turn_fake\",\"status\":\"inProgress\"}}}'); \
         $interrupt = [Console]::In.ReadLine() | ConvertFrom-Json; \
         if ($interrupt.id -ne 4 -or $interrupt.method -ne 'turn/interrupt' -or $interrupt.params.threadId -ne 'thr_fake' -or $interrupt.params.turnId -ne 'turn_fake') { exit 11 }; \
         [Console]::Out.WriteLine('{\"id\":4,\"result\":{}}'); \
         [Console]::Out.WriteLine('{\"method\":\"turn/completed\",\"params\":{\"threadId\":\"thr_fake\",\"turn\":{\"id\":\"turn_fake\",\"status\":\"interrupted\"}}}'); \
         [Console]::In.ReadToEnd() | Out-Null",
    );
    let cancellation_token = CancellationToken::new();
    let cancel_from_thread = cancellation_token.clone();
    let cancel_worker = spawn(move || {
        sleep(Duration::from_secs(1));
        cancel_from_thread.request_cancel("test graceful interruption");
    });
    let started = Instant::now();
    let outcome = cancellation_token
        .with_scope(|cancellation| {
            run_turn_owned(
                &mut command,
                AppServerThreadTarget::Resume {
                    thread_id: "thr_fake".to_owned(),
                },
                "Continue".to_owned(),
                &cancellation,
            )
        })
        .unwrap();
    cancel_worker.join().unwrap();
    assert_eq!(outcome.turn_id, "turn_fake");
    assert_eq!(outcome.status, AppServerTurnFinalStatus::Interrupted);
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn cancellation_times_out_interrupt_then_terminates_child() {
    let mut command = fake_server(
        "$null = [Console]::In.ReadLine(); [Console]::Out.WriteLine('{\"id\":1,\"result\":{}}'); \
         $null = [Console]::In.ReadLine(); $null = [Console]::In.ReadLine(); \
         [Console]::Out.WriteLine('{\"id\":2,\"result\":{\"thread\":{\"id\":\"thr_fake\",\"ephemeral\":false}}}'); \
         $null = [Console]::In.ReadLine(); \
         [Console]::Out.WriteLine('{\"id\":3,\"result\":{\"turn\":{\"id\":\"turn_fake\",\"status\":\"inProgress\"}}}'); \
         Start-Sleep -Seconds 30",
    );
    let cancellation_token = CancellationToken::new();
    let cancel_from_thread = cancellation_token.clone();
    let cancel_worker = spawn(move || {
        sleep(Duration::from_secs(1));
        cancel_from_thread.request_cancel("test turn cancellation");
    });
    let started = Instant::now();
    let result = cancellation_token.with_scope(|cancellation| {
        run_turn_owned(
            &mut command,
            AppServerThreadTarget::Resume {
                thread_id: "thr_fake".to_owned(),
            },
            "Continue".to_owned(),
            &cancellation,
        )
    });
    cancel_worker.join().unwrap();
    let error = result.unwrap_err();
    assert!(
        format!("{error:?}").contains("turn/interrupt did not complete within the grace period")
    );
    assert!(started.elapsed() < Duration::from_secs(5));
}
