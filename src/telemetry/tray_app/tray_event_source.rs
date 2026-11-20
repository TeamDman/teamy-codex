use crate::telemetry::windows_foundation::native::TrayEvent;
use crate::telemetry::windows_foundation::native::TrayEvents;
use std::io;
use std::sync::mpsc::TryRecvError;

pub trait TrayEventSource {
    /// # Errors
    /// Returns an error when the event channel disconnects.
    fn next_event(&mut self) -> io::Result<Option<TrayEvent>>;
    fn dropped(&self) -> u64;
}

impl TrayEventSource for TrayEvents {
    fn next_event(&mut self) -> io::Result<Option<TrayEvent>> {
        match self.try_recv() {
            Ok(event) => Ok(Some(event)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => {
                Err(io::Error::other("tray event channel disconnected"))
            }
        }
    }
    fn dropped(&self) -> u64 {
        Self::dropped(self)
    }
}
