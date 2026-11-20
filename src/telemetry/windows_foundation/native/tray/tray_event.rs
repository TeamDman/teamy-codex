use super::TrayAction;

/// Typed user actions and asynchronous native failures. No command strings are accepted.
#[derive(Debug)]
pub enum TrayEvent {
    Action(TrayAction),
    Error(String),
}
