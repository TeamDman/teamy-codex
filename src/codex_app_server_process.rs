//! Own a short-lived `codex app-server` child for bounded protocol operations.

mod app_server_active_turn;
mod app_server_shared_child_stdin;
mod app_server_supervised_result;
mod app_server_thread_target;
mod owned_app_server_child;

use crate::active_threads::ActiveThreadsReport;
use crate::active_threads::ActiveThreadsRequest;
use crate::active_threads::inspect;
use crate::codex_app_server_stdio::AppServerStdio;
use crate::codex_app_server_stdio::AppServerThreadListPage;
use crate::codex_app_server_stdio::AppServerTurnOutcome;
use crate::codex_app_server_stdio::MAX_CWD_BYTES;
use crate::codex_app_server_stdio::MAX_PROMPT_BYTES;
use crate::codex_app_server_stdio::MAX_THREAD_ID_BYTES;
use crate::codex_app_server_stdio::send_turn_interrupt;
use crate::codex_app_server_websocket::AppServerProtocolIo;
use crate::codex_app_server_websocket::connect;
use app_server_active_turn::AppServerActiveTurn;
use app_server_shared_child_stdin::AppServerSharedChildStdin;
use app_server_supervised_result::AppServerSupervisedResult;
pub use app_server_thread_target::AppServerThreadTarget;
// Keep the previous public import available for existing callers.
pub use app_server_thread_target::AppServerThreadTarget as ThreadTarget;
use eyre::Context;
use eyre::ContextCompat;
use eyre::bail;
use eyre::eyre;
use owned_app_server_child::OwnedAppServerChild;
use std::io::BufReader;
use std::io::Write;
use std::io::{self};
use std::path::Path;
use std::process::ChildStdin;
use std::process::Command;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::mpsc::TryRecvError;
use std::sync::mpsc::{self};
use std::thread::Builder as ThreadBuilder;
use std::time::Duration;
use std::time::Instant;
use teamy_cancellation::CancellationScope;

const CANCELLATION_POLL: Duration = Duration::from_millis(50);
const INTERRUPT_GRACE: Duration = Duration::from_secs(2);

/// Spawn an owned app-server child, list one page, then terminate and reap it.
/// The caller supplies the executable and arguments, allowing controlled
/// fake-server tests without touching Codex user state.
///
/// # Errors
///
/// Returns an error if launch, protocol, cancellation, or cleanup fails.
pub fn list_threads_owned(
    command: &mut Command,
    limit: u32,
    cursor: Option<String>,
    cancellation: &CancellationScope,
) -> eyre::Result<AppServerThreadListPage> {
    run_owned(
        command,
        cancellation,
        move |client, _, _| client.list_threads(limit, cursor.as_deref()),
        Some(Duration::from_secs(15)),
        false,
        false,
    )
}

/// Create or resume one persisted thread, then run and observe one text turn.
/// The turn is forced into a read-only sandbox; approval requests are denied.
///
/// # Errors
///
/// Returns an error if launch, protocol, cancellation, or cleanup fails.
pub fn run_turn_owned(
    command: &mut Command,
    target: AppServerThreadTarget,
    prompt: String,
    cancellation: &CancellationScope,
) -> eyre::Result<AppServerTurnOutcome> {
    if prompt.trim().is_empty() || prompt.len() > MAX_PROMPT_BYTES {
        bail!("prompt must contain 1 to {MAX_PROMPT_BYTES} bytes");
    }
    match &target {
        AppServerThreadTarget::Start { cwd } => {
            if cwd.len() > MAX_CWD_BYTES || !Path::new(cwd).is_absolute() {
                bail!("cwd must be an absolute path of at most {MAX_CWD_BYTES} bytes");
            }
        }
        AppServerThreadTarget::Resume { thread_id } => {
            if thread_id.is_empty() || thread_id.len() > MAX_THREAD_ID_BYTES {
                bail!("thread id must contain 1 to {MAX_THREAD_ID_BYTES} bytes");
            }
        }
    }
    run_owned(
        command,
        cancellation,
        move |client, interrupt_requested, started| {
            let thread = match target {
                AppServerThreadTarget::Start { cwd } => client.start_thread(&cwd)?,
                AppServerThreadTarget::Resume { thread_id } => client.resume_thread(&thread_id)?,
            };
            client.run_turn_with_started(
                &thread,
                &prompt,
                interrupt_requested,
                |thread_id, turn_id, interrupt_request_id| {
                    let _ = started.send(AppServerActiveTurn {
                        thread_id: thread_id.to_owned(),
                        turn_id: turn_id.to_owned(),
                        interrupt_request: interrupt_request_id,
                    });
                },
            )
        },
        None,
        false,
        false,
    )
}

/// Read a bounded snapshot through an owned proxy or explicitly isolated server.
/// Never starts/restarts a shared daemon, resumes threads, or sends turn input.
///
/// # Errors
/// Returns an error for invalid request options or cancellation.
pub fn observe_threads(
    bin: Option<&str>,
    home: Option<&str>,
    socket: Option<&str>,
    request: ActiveThreadsRequest,
    cancellation: &CancellationScope,
) -> eyre::Result<ActiveThreadsReport> {
    if request.limit == Some(0) {
        bail!("--limit must be greater than zero");
    }
    if request.isolated && socket.is_some() {
        bail!("--socket conflicts with --isolated");
    }
    let isolated = request.isolated;
    let mut command = Command::new(bin.unwrap_or("codex"));
    command.arg("app-server");
    if isolated {
        command.arg("--stdio");
    } else {
        command.arg("proxy");
        if let Some(socket) = socket {
            command.args(["--sock", socket]);
        }
    }
    if let Some(home) = home {
        command.env("CODEX_HOME", home);
    }
    match run_owned(
        &mut command,
        cancellation,
        move |client, _, _| inspect(client, &request),
        Some(Duration::from_secs(15)),
        true,
        !isolated,
    ) {
        Ok(report) => Ok(report),
        Err(error) => {
            cancellation.bail_if_cancelled()?;
            // Classify without emitting private protocol payloads. Decode bugs must
            // remain distinct from source unavailability.
            let message = error.to_string();
            let mut report = ActiveThreadsReport::disconnected(isolated);
            if message.contains("observer RPC rejected") {
                report.coverage.connection = "connected".into();
                report
                    .coverage
                    .issues
                    .push("metadata RPC rejected or unsupported by selected server".into());
            } else if message.contains("observer timed out") {
                report.coverage.connection = "timeout".into();
                report
                    .coverage
                    .issues
                    .push("snapshot exceeded 15-second deadline".into());
            } else if error
                .chain()
                .any(|cause| cause.downcast_ref::<io::Error>().is_some())
                || message.contains("app-server closed stdout")
            {
                // Disconnected remains explicit; no rows means no activity conclusion.
            } else {
                bail!(
                    "observer protocol or cleanup failed; possible schema/version mismatch (private payload withheld)"
                );
            }
            Ok(report)
        }
    }
}

fn run_owned<T, F>(
    command: &mut Command,
    cancellation: &CancellationScope,
    operation: F,
    timeout: Option<Duration>,
    observer: bool,
    websocket: bool,
) -> eyre::Result<T>
where
    T: Send + 'static,
    F: FnOnce(
            &mut AppServerStdio<Box<dyn io::BufRead + Send>, Box<dyn Write + Send>>,
            &AtomicBool,
            &mpsc::SyncSender<AppServerActiveTurn>,
        ) -> eyre::Result<T>
        + Send
        + 'static,
{
    cancellation.bail_if_cancelled()?;
    let child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .wrap_err("could not launch Codex app-server")?;
    let mut child = OwnedAppServerChild {
        child,
        reaped: false,
    };
    let stdin = child
        .child
        .stdin
        .take()
        .context("app-server stdin not piped")?;
    let stdout = child
        .child
        .stdout
        .take()
        .context("app-server stdout not piped")?;
    let mut stderr = child
        .child
        .stderr
        .take()
        .context("app-server stderr not piped")?;

    // The protocol reader may block on stdout. A separate, frame-atomic
    // writer can request an interrupt without taking ownership from it.
    let shared_stdin = Arc::new(Mutex::new(stdin));
    let protocol_stdin = AppServerSharedChildStdin(Arc::clone(&shared_stdin));
    let interrupt_requested = Arc::new(AtomicBool::new(false));
    let protocol_interrupt = Arc::clone(&interrupt_requested);
    let (started_sender, started_receiver) = mpsc::sync_channel(1);
    let (sender, receiver) = mpsc::sync_channel(1);
    let protocol_worker = ThreadBuilder::new()
        .name("codex-app-server-stdio".to_owned())
        .spawn(move || {
            let result = (|| {
                let (reader, writer): AppServerProtocolIo = if websocket {
                    connect(stdout, protocol_stdin)?
                } else {
                    (Box::new(BufReader::new(stdout)), Box::new(protocol_stdin))
                };
                let mut client = AppServerStdio::new(reader, writer);
                let initialized = if observer {
                    client.initialize_observer()
                } else {
                    client.initialize()
                };
                initialized
                    .and_then(|()| operation(&mut client, &protocol_interrupt, &started_sender))
            })();
            let _ = sender.send(result);
        })
        .wrap_err("could not start app-server protocol reader")?;
    let stderr_worker = ThreadBuilder::new()
        .name("codex-app-server-stderr".to_owned())
        .spawn(move || io::copy(&mut stderr, &mut io::sink()))
        .wrap_err("could not start app-server stderr drainer")?;

    let AppServerSupervisedResult {
        response,
        interrupt_worker,
        interrupt_attempted,
    } = supervise(
        &receiver,
        &started_receiver,
        &shared_stdin,
        &interrupt_requested,
        cancellation,
        timeout,
    );

    child.terminate_and_reap()?;
    protocol_worker
        .join()
        .map_err(|_panic| eyre!("app-server protocol reader panicked"))?;
    if let Some(worker) = interrupt_worker {
        worker
            .join()
            .map_err(|_panic| eyre!("app-server interrupt writer panicked"))?;
    }
    stderr_worker
        .join()
        .map_err(|_panic| eyre!("app-server stderr drainer panicked"))?
        .wrap_err("could not drain app-server stderr")?;
    if !interrupt_attempted {
        cancellation.bail_if_cancelled()?;
    }
    response
}

fn supervise<T>(
    receiver: &mpsc::Receiver<eyre::Result<T>>,
    started_receiver: &mpsc::Receiver<AppServerActiveTurn>,
    shared_stdin: &Arc<Mutex<ChildStdin>>,
    interrupt_requested: &Arc<AtomicBool>,
    cancellation: &CancellationScope,
    timeout: Option<Duration>,
) -> AppServerSupervisedResult<T> {
    let (interrupt_sender, interrupt_receiver) = mpsc::sync_channel(1);
    let mut active_turn = None;
    let mut interrupt_deadline = None;
    let mut interrupt_worker = None;
    let deadline = timeout.map(|timeout| Instant::now() + timeout);
    let response = loop {
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            break Err(eyre!("observer timed out"));
        }
        match receiver.try_recv() {
            Ok(result) => break result,
            Err(TryRecvError::Disconnected) => {
                break Err(eyre!("app-server protocol reader stopped without a result"));
            }
            Err(TryRecvError::Empty) => {}
        }
        if active_turn.is_none()
            && let Ok(started) = started_receiver.try_recv()
        {
            active_turn = Some(started);
        }
        if interrupt_deadline.is_none() {
            if let Err(error) = cancellation.bail_if_cancelled() {
                let Some(AppServerActiveTurn {
                    thread_id,
                    turn_id,
                    interrupt_request,
                }) = active_turn.take()
                else {
                    break Err(error.into());
                };
                interrupt_requested.store(true, Ordering::Release);
                let mut writer = AppServerSharedChildStdin(Arc::clone(shared_stdin));
                let result_sender = interrupt_sender.clone();
                match ThreadBuilder::new()
                    .name("codex-app-server-interrupt".to_owned())
                    .spawn(move || {
                        let result = send_turn_interrupt(
                            &mut writer,
                            interrupt_request,
                            &thread_id,
                            &turn_id,
                        );
                        let _ = result_sender.send(result);
                    }) {
                    Ok(worker) => interrupt_worker = Some(worker),
                    Err(error) => {
                        break Err(error).wrap_err("could not start app-server interrupt writer");
                    }
                }
                interrupt_deadline = Some(Instant::now() + INTERRUPT_GRACE);
            }
        } else {
            if let Ok(Err(error)) = interrupt_receiver.try_recv() {
                break Err(error).wrap_err("could not send turn/interrupt");
            }
            if interrupt_deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                break Err(eyre!(
                    "turn/interrupt did not complete within the grace period"
                ));
            }
        }
        let wait = interrupt_deadline.map_or(CANCELLATION_POLL, |deadline| {
            deadline
                .saturating_duration_since(Instant::now())
                .min(CANCELLATION_POLL)
        });
        match receiver.recv_timeout(wait) {
            Ok(result) => break result,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                break Err(eyre!("app-server protocol reader stopped without a result"));
            }
        }
    };
    AppServerSupervisedResult {
        response,
        interrupt_worker,
        interrupt_attempted: interrupt_deadline.is_some(),
    }
}

#[cfg(all(test, windows))]
mod tests {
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
            format!("{error:?}")
                .contains("turn/interrupt did not complete within the grace period")
        );
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
