use super::TrayEvent;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::sync::mpsc;

#[derive(Clone, Debug)]
pub(in crate::telemetry::windows_foundation::native) struct TrayEventSink {
    pub(super) sender: mpsc::SyncSender<TrayEvent>,
    pub(super) dropped: Arc<AtomicU64>,
}
impl TrayEventSink {
    pub(super) fn send(&self, event: TrayEvent) {
        if self.sender.try_send(event).is_err() {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}
