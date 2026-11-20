use std::io;

/// Native behavior is supplied by the application, on its message-loop owner.
pub trait DesktopBackend {
    /// # Errors
    /// Returns an error if creating the tray entry fails.
    fn create_tray(&mut self) -> io::Result<()>;
    /// # Errors
    /// Returns an error if removing the tray entry fails.
    fn remove_tray(&mut self) -> io::Result<()>;
    /// # Errors
    /// Returns an error if changing the owned console fails.
    fn set_owned_console_visible(&mut self, visible: bool) -> io::Result<()>;
}
