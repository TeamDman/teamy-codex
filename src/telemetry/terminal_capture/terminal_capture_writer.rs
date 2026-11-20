use super::TerminalCapture;
use std::io;
use std::io::Write;

const CAPACITY: usize = 512;
const MAX_RECORD_BYTES: usize = 8192;
#[derive(Debug)]
pub struct TerminalCaptureWriter {
    capture: TerminalCapture,
    bytes: Vec<u8>,
    truncated: bool,
}

impl Write for TerminalCaptureWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let available = MAX_RECORD_BYTES.saturating_sub(self.bytes.len());
        let count = buf.len().min(available);
        self.bytes.extend_from_slice(&buf[..count]);
        self.truncated |= count < buf.len();
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for TerminalCaptureWriter {
    fn drop(&mut self) {
        if self.bytes.is_empty() {
            return;
        }
        let mut message = String::from_utf8_lossy(&self.bytes).into_owned();
        if self.truncated {
            message.push_str(" [log truncated]");
        }
        if let Ok(mut state) = self.capture.0.lock() {
            if !state.active {
                drop(state);
                let _ = io::stderr().write_all(message.as_bytes());
                return;
            }
            if state.records.len() == CAPACITY {
                state.records.pop_front();
                state.dropped = state.dropped.saturating_add(1);
            }
            state.next = state.next.saturating_add(1);
            let id = state.next;
            state.records.push_back((id, message));
        }
    }
}

impl TerminalCaptureWriter {
    pub(super) fn new(capture: TerminalCapture) -> Self {
        Self {
            capture,
            bytes: Vec::new(),
            truncated: false,
        }
    }
}
