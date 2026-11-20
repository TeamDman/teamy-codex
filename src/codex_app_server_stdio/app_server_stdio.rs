use super::AppServerThreadHandle;
use super::AppServerThreadListPage;
use super::AppServerTurnOutcome;
use super::MAX_CWD_BYTES;
use super::MAX_MESSAGES_PER_PHASE;
use super::MAX_PROMPT_BYTES;
use super::MAX_THREAD_ID_BYTES;
use super::MAX_THREAD_LIST_LIMIT;
use super::app_server_turn_accumulator::AppServerTurnAccumulator;
use super::wire::AppServerClientInfo;
use super::wire::AppServerDecisionResult;
use super::wire::AppServerElicitationDeniedResult;
use super::wire::AppServerEmptyParams;
use super::wire::AppServerInitializeParams;
use super::wire::AppServerInitializeRequest;
use super::wire::AppServerInitializedNotification;
use super::wire::AppServerObserverRequest;
use super::wire::AppServerPermissionDeniedResult;
use super::wire::AppServerReadOnlySandboxPolicy;
use super::wire::AppServerRequestScope;
use super::wire::AppServerRpcDecisionResponse;
use super::wire::AppServerRpcElicitationDeniedResponse;
use super::wire::AppServerRpcEnvelope;
use super::wire::AppServerRpcError;
use super::wire::AppServerRpcErrorResponse;
use super::wire::AppServerRpcPermissionDeniedResponse;
use super::wire::AppServerTextInput;
use super::wire::AppServerThreadListParams;
use super::wire::AppServerThreadListRequest;
use super::wire::AppServerThreadResponse;
use super::wire::AppServerThreadResumeParams;
use super::wire::AppServerThreadResumeRequest;
use super::wire::AppServerThreadStartParams;
use super::wire::AppServerThreadStartRequest;
use super::wire::AppServerTurnInterruptParams;
use super::wire::AppServerTurnInterruptRequest;
use super::wire::AppServerTurnStartParams;
use super::wire::AppServerTurnStartRequest;
use super::wire::AppServerTurnStartResponse;
use eyre::Context;
use eyre::ContextCompat;
use eyre::bail;
use facet::Facet;
use facet_json::RawJson;
use std::fmt;
use std::fmt::Debug;
use std::fmt::Formatter;
use std::io::BufRead;
use std::io::Read;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

const MAX_MESSAGE_BYTES: usize = 2 * 1024 * 1024;

/// Synchronous JSONL adapter. The caller owns the child process and its
/// lifetime; this type never spawns a process or grants server requests.
pub struct AppServerStdio<R, W> {
    reader: R,
    writer: W,
    next_id: u64,
}

impl<R, W> Debug for AppServerStdio<R, W> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppServerStdio")
            .field("next_id", &self.next_id)
            .finish_non_exhaustive()
    }
}

impl<R: BufRead, W: Write> AppServerStdio<R, W> {
    pub fn new(reader: R, writer: W) -> Self {
        Self {
            reader,
            writer,
            next_id: 1,
        }
    }

    /// Perform the app-server handshake, including the `initialized` event.
    ///
    /// # Errors
    ///
    /// Returns an error for malformed, rejected, oversized, or interrupted
    /// protocol messages, or if either stdio stream fails.
    pub fn initialize(&mut self) -> eyre::Result<()> {
        let id = self.allocate_id()?;
        self.send(&AppServerInitializeRequest {
            id,
            method: "initialize",
            params: AppServerInitializeParams {
                client_info: AppServerClientInfo {
                    name: "teamy-codex",
                    title: "Teamy Codex",
                    version: env!("CARGO_PKG_VERSION"),
                },
            },
        })?;
        self.await_response(id, None)?;
        self.send(&AppServerInitializedNotification {
            method: "initialized",
            params: AppServerEmptyParams {},
        })
    }

    /// List one page without asking the server to scan and repair session
    /// metadata. This never creates or resumes a task.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid limit, malformed or rejected protocol
    /// messages, or if either stdio stream fails.
    pub fn list_threads(
        &mut self,
        limit: u32,
        cursor: Option<&str>,
    ) -> eyre::Result<AppServerThreadListPage> {
        if !(1..=MAX_THREAD_LIST_LIMIT).contains(&limit) {
            bail!("thread/list limit must be between 1 and {MAX_THREAD_LIST_LIMIT}");
        }
        if cursor.is_some_and(|value| value.len() > 8192) {
            bail!("thread/list cursor exceeds size limit");
        }
        let id = self.allocate_id()?;
        self.send(&AppServerThreadListRequest {
            id,
            method: "thread/list",
            params: AppServerThreadListParams {
                limit,
                cursor,
                source_kinds: vec!["cli", "vscode", "appServer"],
                use_state_db_only: true,
            },
        })?;
        let result = self.await_response(id, None)?;
        let page: AppServerThreadListPage =
            facet_json::from_str(&result).wrap_err("invalid thread/list result")?;
        if page.data.len() > limit as usize {
            bail!("thread/list result exceeded requested limit");
        }
        Ok(page)
    }

    /// Create a persisted thread with a read-only sandbox.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid working directory or protocol failure.
    pub fn start_thread(&mut self, cwd: &str) -> eyre::Result<AppServerThreadHandle> {
        if cwd.len() > MAX_CWD_BYTES || !Path::new(cwd).is_absolute() {
            bail!("thread/start cwd must be an absolute path of at most {MAX_CWD_BYTES} bytes");
        }
        let id = self.allocate_id()?;
        self.send(&AppServerThreadStartRequest {
            id,
            method: "thread/start",
            params: AppServerThreadStartParams {
                cwd,
                ephemeral: false,
                sandbox: "read-only",
                service_name: "teamy-codex",
            },
        })?;
        let result = self.await_response(id, None)?;
        let response: AppServerThreadResponse =
            facet_json::from_str(&result).wrap_err("invalid thread/start result")?;
        if response.thread.id.is_empty() || response.thread.ephemeral {
            bail!("thread/start did not return a persisted thread id");
        }
        Ok(response.thread)
    }

    /// Resume a persisted thread by id without starting a turn.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid id or protocol failure.
    pub fn resume_thread(&mut self, thread_id: &str) -> eyre::Result<AppServerThreadHandle> {
        if thread_id.is_empty() || thread_id.len() > MAX_THREAD_ID_BYTES {
            bail!("thread/resume id must contain 1 to {MAX_THREAD_ID_BYTES} bytes");
        }
        let id = self.allocate_id()?;
        self.send(&AppServerThreadResumeRequest {
            id,
            method: "thread/resume",
            params: AppServerThreadResumeParams { thread_id },
        })?;
        let result = self.await_response(id, None)?;
        let response: AppServerThreadResponse =
            facet_json::from_str(&result).wrap_err("invalid thread/resume result")?;
        if response.thread.id != thread_id || response.thread.ephemeral {
            bail!("thread/resume returned a different or ephemeral thread");
        }
        Ok(response.thread)
    }

    /// Start one text turn under read-only sandboxing and drain until the
    /// authoritative `turn/completed` notification arrives.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid input, protocol failure, or premature EOF.
    pub fn run_turn(
        &mut self,
        thread: &AppServerThreadHandle,
        prompt: &str,
    ) -> eyre::Result<AppServerTurnOutcome> {
        self.run_turn_with_started(thread, prompt, &AtomicBool::new(false), |_, _, _| {})
    }

    pub(crate) fn run_turn_with_started<F: FnOnce(&str, &str, u64)>(
        &mut self,
        thread: &AppServerThreadHandle,
        prompt: &str,
        interrupt_requested: &AtomicBool,
        on_started: F,
    ) -> eyre::Result<AppServerTurnOutcome> {
        if prompt.trim().is_empty() || prompt.len() > MAX_PROMPT_BYTES {
            bail!("turn/start prompt must contain 1 to {MAX_PROMPT_BYTES} bytes");
        }
        let id = self.allocate_id()?;
        self.send(&AppServerTurnStartRequest {
            id,
            method: "turn/start",
            params: AppServerTurnStartParams {
                thread_id: &thread.id,
                input: vec![AppServerTextInput {
                    kind: "text",
                    text: prompt,
                }],
                approval_policy: "on-request",
                sandbox_policy: AppServerReadOnlySandboxPolicy {
                    kind: "readOnly",
                    network_access: false,
                },
            },
        })?;
        let mut events = AppServerTurnAccumulator::new(&thread.id);
        let result = self.await_response(id, Some(&mut events))?;
        let response: AppServerTurnStartResponse =
            facet_json::from_str(&result).wrap_err("invalid turn/start result")?;
        if response.turn.id.is_empty() || response.turn.status != "inProgress" {
            bail!("turn/start did not return an in-progress turn id");
        }
        events.bind_turn_id(&response.turn.id)?;
        let interrupt_request_id = self.allocate_id()?;
        on_started(&thread.id, &response.turn.id, interrupt_request_id);
        self.drain_turn(&mut events, interrupt_requested, interrupt_request_id)?;
        events.into_outcome()
    }

    fn allocate_id(&mut self) -> eyre::Result<u64> {
        let id = self.next_id;
        self.next_id = id.checked_add(1).context("JSON-RPC request id exhausted")?;
        Ok(id)
    }

    fn send<'a, T: Facet<'a>>(&mut self, value: &T) -> eyre::Result<()> {
        write_json_line(&mut self.writer, value)
    }

    /// Handshake without making decisions on another client's server requests.
    ///
    /// # Errors
    /// Returns an error if the handshake fails.
    pub fn initialize_observer(&mut self) -> eyre::Result<()> {
        let _: AppServerEmptyParams = self.observe_rpc(
            "initialize",
            AppServerInitializeParams {
                client_info: AppServerClientInfo {
                    name: "teamy-codex-observer",
                    title: "Teamy Codex Observer",
                    version: env!("CARGO_PKG_VERSION"),
                },
            },
        )?;
        self.send(&AppServerInitializedNotification {
            method: "initialized",
            params: AppServerEmptyParams {},
        })
    }

    /// Read-only observer RPC. Unsolicited requests are never answered, so observing
    /// a shared runtime cannot approve or deny another client's work.
    ///
    /// # Errors
    /// Returns an error for malformed, rejected, or oversized messages.
    pub fn observe_rpc<'a, P: Facet<'a>, T: Facet<'static>>(
        &mut self,
        method: &'a str,
        params: P,
    ) -> eyre::Result<T> {
        if !matches!(
            method,
            "initialize"
                | "thread/list"
                | "thread/loaded/list"
                | "thread/read"
                | "thread/items/list"
                | "thread/turns/list"
        ) {
            bail!("observer method is not read-only");
        }
        let id = self.allocate_id()?;
        self.send(&AppServerObserverRequest { id, method, params })?;
        for _ in 0..MAX_MESSAGES_PER_PHASE {
            let line = self.read_line()?;
            let envelope: AppServerRpcEnvelope<'_> = facet_json::from_str_borrowed(&line)?;
            if envelope.method.is_some() {
                continue;
            }
            let raw_id = envelope.id.context("observer response omitted id")?;
            let response_id: u64 = facet_json::from_str(raw_id.as_str())?;
            if response_id != id {
                bail!("unexpected observer response id");
            }
            if envelope.error.is_some() {
                bail!("observer RPC rejected by server");
            }
            let result = envelope
                .result
                .context("observer response omitted result")?;
            return facet_json::from_str(result.as_str()).wrap_err("invalid observer result");
        }
        bail!("too many observer messages before response");
    }

    fn await_response(
        &mut self,
        expected_id: u64,
        mut events: Option<&mut AppServerTurnAccumulator>,
    ) -> eyre::Result<String> {
        for _ in 0..MAX_MESSAGES_PER_PHASE {
            let line = self.read_line()?;
            let envelope: AppServerRpcEnvelope<'_> =
                facet_json::from_str_borrowed(&line).wrap_err("invalid JSON-RPC envelope")?;
            let Some(raw_id) = envelope.id.as_ref() else {
                let method = envelope
                    .method
                    .as_deref()
                    .context("JSON-RPC message omitted id and method")?;
                if let Some(state) = events.as_deref_mut() {
                    state.observe(method, envelope.params.as_ref())?;
                }
                continue;
            };
            if let Some(method) = envelope.method.as_deref() {
                self.answer_server_request(
                    raw_id,
                    method,
                    envelope.params.as_ref(),
                    events.as_deref_mut(),
                )?;
                continue;
            }
            let id: u64 = facet_json::from_str(raw_id.as_str())
                .wrap_err("response id was not an unsigned integer")?;
            if id != expected_id {
                bail!("unexpected JSON-RPC response id {id}; expected {expected_id}");
            }
            if let Some(error) = envelope.error {
                bail!("app-server rejected request {id}: {}", error.as_str());
            }
            return envelope
                .result
                .map(|result| result.as_str().to_owned())
                .context("JSON-RPC response omitted result");
        }
        bail!("app-server sent too many messages before a response");
    }

    fn drain_turn(
        &mut self,
        events: &mut AppServerTurnAccumulator,
        interrupt_requested: &AtomicBool,
        interrupt_request_id: u64,
    ) -> eyre::Result<()> {
        let mut interrupt_acknowledged = false;
        for _ in 0..MAX_MESSAGES_PER_PHASE {
            if events.completion.is_some() {
                return Ok(());
            }
            let line = self.read_line()?;
            let envelope: AppServerRpcEnvelope<'_> =
                facet_json::from_str_borrowed(&line).wrap_err("invalid JSON-RPC envelope")?;
            match (envelope.id.as_ref(), envelope.method.as_deref()) {
                (Some(id), Some(method)) => {
                    self.answer_server_request(id, method, envelope.params.as_ref(), Some(events))?;
                }
                (None, Some(method)) => events.observe(method, envelope.params.as_ref())?,
                (Some(id), None) => {
                    let response_id: u64 = facet_json::from_str(id.as_str())
                        .wrap_err("response id was not an unsigned integer")?;
                    if response_id != interrupt_request_id
                        || !interrupt_requested.load(Ordering::Acquire)
                        || interrupt_acknowledged
                    {
                        bail!("unexpected JSON-RPC response during turn");
                    }
                    if let Some(error) = envelope.error {
                        bail!("app-server rejected turn/interrupt: {}", error.as_str());
                    }
                    let result = envelope
                        .result
                        .context("turn/interrupt response omitted result")?;
                    let _: AppServerEmptyParams = facet_json::from_str(result.as_str())
                        .wrap_err("invalid turn/interrupt result")?;
                    interrupt_acknowledged = true;
                }
                (None, None) => {
                    bail!("JSON-RPC message omitted id and method");
                }
            }
        }
        bail!("app-server turn emitted too many messages");
    }

    fn answer_server_request(
        &mut self,
        id: &RawJson<'_>,
        method: &str,
        params: Option<&RawJson<'_>>,
        events: Option<&mut AppServerTurnAccumulator>,
    ) -> eyre::Result<()> {
        let Some(state) = events else {
            return self.reject_server_request(id);
        };

        let known_denial = matches!(
            method,
            "item/commandExecution/requestApproval"
                | "item/fileChange/requestApproval"
                | "item/permissions/requestApproval"
                | "mcpServer/elicitation/request"
        );
        if known_denial {
            let params = params.context("approval request omitted params")?;
            let scope: AppServerRequestScope =
                facet_json::from_str(params.as_str()).wrap_err("invalid approval request scope")?;
            if scope.thread_id != state.thread_id
                || state
                    .turn_id
                    .as_ref()
                    .is_some_and(|turn_id| scope.turn_id.as_ref() != Some(turn_id))
            {
                bail!("approval request referred to a different thread or turn");
            }
            if method != "mcpServer/elicitation/request" && scope.turn_id.is_none() {
                bail!("approval request omitted turnId");
            }
        }

        match method {
            "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
                self.send(&AppServerRpcDecisionResponse {
                    id: id.clone(),
                    result: AppServerDecisionResult {
                        decision: "decline",
                    },
                })?;
            }
            "item/permissions/requestApproval" => {
                self.send(&AppServerRpcPermissionDeniedResponse {
                    id: id.clone(),
                    result: AppServerPermissionDeniedResult {
                        permissions: AppServerEmptyParams {},
                    },
                })?;
            }
            "mcpServer/elicitation/request" => {
                self.send(&AppServerRpcElicitationDeniedResponse {
                    id: id.clone(),
                    result: AppServerElicitationDeniedResult {
                        action: "decline",
                        content: None,
                    },
                })?;
            }
            _ => self.reject_server_request(id)?,
        }
        state.requests_declined = state
            .requests_declined
            .checked_add(1)
            .context("app-server request count overflow")?;
        Ok(())
    }

    fn reject_server_request(&mut self, id: &RawJson<'_>) -> eyre::Result<()> {
        self.send(&AppServerRpcErrorResponse {
            id: id.clone(),
            error: AppServerRpcError {
                code: -32601,
                message: "unsupported app-server request",
            },
        })
    }

    fn read_line(&mut self) -> eyre::Result<String> {
        let mut line = Vec::new();
        let mut bounded = (&mut self.reader).take((MAX_MESSAGE_BYTES + 1) as u64);
        bounded.read_until(b'\n', &mut line)?;
        if line.len() > MAX_MESSAGE_BYTES {
            bail!("incoming JSON-RPC message exceeds size limit");
        }
        if line.last() != Some(&b'\n') {
            bail!("app-server closed stdout before completing a JSON-RPC message");
        }
        String::from_utf8(line).wrap_err("app-server sent non-UTF-8 JSON-RPC")
    }
}

/// Send one cancellation request from the process owner while the protocol
/// reader is blocked on turn events. The shared writer must keep each JSONL
/// frame atomic across threads.
pub(crate) fn send_turn_interrupt<W: Write>(
    writer: &mut W,
    request_id: u64,
    thread_id: &str,
    turn_id: &str,
) -> eyre::Result<()> {
    write_json_line(
        writer,
        &AppServerTurnInterruptRequest {
            id: request_id,
            method: "turn/interrupt",
            params: AppServerTurnInterruptParams { thread_id, turn_id },
        },
    )
}

fn write_json_line<'a, T: Facet<'a>, W: Write>(writer: &mut W, value: &T) -> eyre::Result<()> {
    let mut line = facet_json::to_vec(value).wrap_err("could not serialize JSON-RPC message")?;
    if line.len() > MAX_MESSAGE_BYTES {
        bail!("outgoing JSON-RPC message exceeds size limit");
    }
    line.push(b'\n');
    writer.write_all(&line)?;
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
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
}
