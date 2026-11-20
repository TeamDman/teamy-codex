//! Copied from teamy-rust-cli commit d3e304a; paths are nested under telemetry.
mod child_channel;
mod history;
mod history_entry;
mod history_stats;
mod launcher;
mod protocol;
mod supervisor;

pub use child_channel::connect_child;
pub use history::History;
pub use history_entry::HistoryEntry;
pub use history_entry::HistoryEntry as Entry;
pub use history_stats::HistoryStats;
pub use launcher::UiChildConsole;
pub use launcher::UiChildConsole as ChildConsole;
pub use protocol::MAX_APP_BYTES;
pub use protocol::MAX_FRAME_BYTES;
pub use protocol::Message;
pub use protocol::read_message;
pub use protocol::read_next;
pub use protocol::write_message;
pub use supervisor::ChildEvent;
pub use supervisor::Supervisor;
pub use supervisor::UiChildEvent;
pub use supervisor::UiProcessSupervisor;
