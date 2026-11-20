//! Explicit Windows backend; constructing it does not activate a tray or console.
mod native_desktop_backend;
mod owned_console;
mod tray;

pub use native_desktop_backend::NativeDesktopBackend;
pub use owned_console::OwnedConsole;
pub use tray::TrayEvent;
pub use tray::TrayEvents;
