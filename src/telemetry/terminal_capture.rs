//! Bounded process-local human logs while an inline terminal owns stderr.
mod terminal_capture_state;
mod terminal_capture_writer;

use std::io::Write;
use std::io::{self};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use terminal_capture_state::TerminalCaptureState;
pub use terminal_capture_writer::TerminalCaptureWriter;
pub use terminal_capture_writer::TerminalCaptureWriter as CaptureWriter;
use tracing_subscriber::fmt::MakeWriter;

static CAPTURE: OnceLock<TerminalCapture> = OnceLock::new();

#[derive(Clone, Debug, Default)]
pub struct TerminalCapture(Arc<Mutex<TerminalCaptureState>>);

impl TerminalCapture {
    pub fn install() -> Self {
        CAPTURE.get_or_init(Self::default).clone()
    }
    pub fn current() -> Option<Self> {
        CAPTURE.get().cloned()
    }

    /// Read pending records without acknowledging them.
    ///
    /// # Errors
    /// Returns an error when the buffer lock is poisoned.
    pub fn snapshot(&self) -> io::Result<(Vec<(u64, String)>, u64)> {
        self.snapshot_limit(usize::MAX)
    }

    /// Read at most `limit` pending records without acknowledging them.
    ///
    /// # Errors
    /// Returns an error when the buffer lock is poisoned.
    pub fn snapshot_limit(&self, limit: usize) -> io::Result<(Vec<(u64, String)>, u64)> {
        let state = self
            .0
            .lock()
            .map_err(|_poisoned| io::Error::other("terminal log buffer poisoned"))?;
        Ok((
            state.records.iter().take(limit).cloned().collect(),
            state.dropped,
        ))
    }
    /// Acknowledge only after the caller has successfully printed these records.
    ///
    /// # Errors
    /// Returns an error when the buffer lock is poisoned.
    pub fn acknowledge(&self, through: u64) -> io::Result<()> {
        let mut state = self
            .0
            .lock()
            .map_err(|_poisoned| io::Error::other("terminal log buffer poisoned"))?;
        while state.records.front().is_some_and(|(id, _)| *id <= through) {
            state.records.pop_front();
        }
        Ok(())
    }
    /// Restore ordinary stderr logging and replay records not yet displayed.
    ///
    /// # Errors
    /// Returns an error when the buffer is poisoned or the writer fails.
    pub fn finish(&self, mut writer: impl Write) -> io::Result<()> {
        let mut state = self
            .0
            .lock()
            .map_err(|_poisoned| io::Error::other("terminal log buffer poisoned"))?;
        state.active = false;
        while let Some((_, record)) = state.records.front() {
            writer.write_all(record.as_bytes())?;
            writer.flush()?;
            state.records.pop_front();
        }
        writer.flush()
    }
}

impl<'a> MakeWriter<'a> for TerminalCapture {
    type Writer = TerminalCaptureWriter;
    fn make_writer(&'a self) -> Self::Writer {
        TerminalCaptureWriter::new(self.clone())
    }
}
