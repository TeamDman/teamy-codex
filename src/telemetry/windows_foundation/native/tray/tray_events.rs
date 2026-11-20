use super::TrayEvent;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::sync::mpsc;

/// Bounded, nonblocking event delivery. A full or disconnected queue increments loss.
#[derive(Debug)]
pub struct TrayEvents {
    pub(super) receiver: mpsc::Receiver<TrayEvent>,
    pub(super) dropped: Arc<AtomicU64>,
}
impl TrayEvents {
    /// Receive one event without blocking.
    /// # Errors
    /// Returns an error when no event is ready or all senders have disconnected.
    pub fn try_recv(&self) -> Result<TrayEvent, mpsc::TryRecvError> {
        self.receiver.try_recv()
    }
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}
