//! Minimal, owned JSON-RPC transport for `codex app-server` over stdio.
//!
//! This module deliberately does not depend on the community Codex SDK. It
//! implements bounded thread/list, start/resume, and one-turn operations.

mod app_server_stdio;
mod app_server_thread;
mod app_server_thread_handle;
mod app_server_thread_list_page;
mod app_server_turn_accumulator;
mod app_server_turn_final_status;
mod app_server_turn_outcome;
mod wire;

pub use app_server_stdio::AppServerStdio;
pub(crate) use app_server_stdio::send_turn_interrupt;
pub use app_server_thread::AppServerThread;
pub use app_server_thread_handle::AppServerThreadHandle;
// Keep the existing library imports available during the type-name transition.
pub use app_server_thread_handle::AppServerThreadHandle as ThreadHandle;
pub use app_server_thread_list_page::AppServerThreadListPage;
pub use app_server_thread_list_page::AppServerThreadListPage as ThreadListPage;
pub use app_server_turn_final_status::AppServerTurnFinalStatus;
pub use app_server_turn_final_status::AppServerTurnFinalStatus as TurnFinalStatus;
pub use app_server_turn_outcome::AppServerTurnOutcome;
pub use app_server_turn_outcome::AppServerTurnOutcome as TurnOutcome;

pub const MAX_PROMPT_BYTES: usize = 32 * 1024;
pub const MAX_CWD_BYTES: usize = 4096;
pub const MAX_THREAD_ID_BYTES: usize = 256;
pub const MAX_THREAD_LIST_LIMIT: u32 = 100;
const MAX_MESSAGES_PER_PHASE: u32 = 10_000;
