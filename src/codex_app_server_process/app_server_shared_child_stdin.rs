use std::io;
use std::io::Write;
use std::process::ChildStdin;
use std::sync::Arc;
use std::sync::Mutex;

pub(super) struct AppServerSharedChildStdin(pub(super) Arc<Mutex<ChildStdin>>);

impl Write for AppServerSharedChildStdin {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut writer = self
            .0
            .lock()
            .map_err(|_poison| io::Error::other("app-server stdin lock poisoned"))?;
        // The adapter writes an entire JSONL frame in one call, so keeping
        // this lock through write_all prevents interleaved request bytes.
        writer.write_all(buf)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0
            .lock()
            .map_err(|_poison| io::Error::other("app-server stdin lock poisoned"))?
            .flush()
    }
}
