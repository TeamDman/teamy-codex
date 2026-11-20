use super::super::Message;
use std::process::ExitStatus;

#[derive(Debug)]
pub enum UiChildEvent {
    Message(Message),
    /// The child's output pipe closed, even if the process is still alive.
    Disconnected,
    Exited(ExitStatus),
    Failed(String),
}
