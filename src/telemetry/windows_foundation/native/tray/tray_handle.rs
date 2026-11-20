use super::TrayEventSink;
use super::TrayShutdownEvent;
use super::message_thread;
use std::io;
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::thread::JoinHandle;
use std::time::Duration;

#[derive(Debug)]
pub(in crate::telemetry::windows_foundation::native) struct TrayHandle {
    shutdown: Arc<TrayShutdownEvent>,
    finished: mpsc::Receiver<io::Result<()>>,
    thread: Option<JoinHandle<()>>,
}
impl TrayHandle {
    pub(in crate::telemetry::windows_foundation::native) fn finished(&self) -> bool {
        self.thread.is_none()
    }
    fn finish(&mut self, result: io::Result<()>) -> io::Result<()> {
        if let Some(thread) = self.thread.take() {
            thread
                .join()
                .map_err(|_panic| io::Error::other("tray thread panicked"))?;
        }
        result
    }
    pub(in crate::telemetry::windows_foundation::native) fn start(
        events: TrayEventSink,
    ) -> io::Result<Self> {
        let shutdown = Arc::new(TrayShutdownEvent::new()?);
        let thread_shutdown = Arc::clone(&shutdown);
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let (done_tx, done_rx) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("teamy-tray".into())
            .spawn(move || {
                let result = message_thread(events, &ready_tx, &thread_shutdown);
                if let Err(error) = &result {
                    let _ = ready_tx.try_send(Err(error.to_string()));
                }
                let _ = done_tx.send(result);
            })?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                shutdown,
                finished: done_rx,
                thread: Some(thread),
            }),
            Ok(Err(error)) => {
                let _ = thread.join();
                Err(io::Error::other(error))
            }
            Err(_) => {
                let _ = thread.join();
                Err(io::Error::other("tray startup thread stopped"))
            }
        }
    }
    pub(in crate::telemetry::windows_foundation::native) fn shutdown(&mut self) -> io::Result<()> {
        match self.finished.try_recv() {
            Ok(result) => return self.finish(result),
            Err(mpsc::TryRecvError::Disconnected) => {
                return self.finish(Err(io::Error::other("tray completion disconnected")));
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
        self.shutdown.signal()?;
        match self.finished.recv_timeout(Duration::from_secs(2)) {
            Ok(result) => self.finish(result),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "tray shutdown pending; retry",
            )),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                self.finish(Err(io::Error::other("tray completion disconnected")))
            }
        }
    }
}

impl Drop for TrayHandle {
    fn drop(&mut self) {
        if self.thread.is_some() {
            let _ = self.shutdown();
        }
    }
}
