//! Optional tray and console state. Nothing is started without an explicit call.
mod console_state;
mod desktop_backend;
mod desktop_session;
pub mod native;
mod tray_action;

pub use console_state::ConsoleState;
pub use desktop_backend::DesktopBackend;
pub use desktop_session::DesktopSession;
pub use tray_action::TrayAction;
