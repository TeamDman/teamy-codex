use std::io;
use std::io::Read;
use std::io::Write;

pub(super) struct AppServerWebSocketDuplex<R, W> {
    pub(super) reader: R,
    pub(super) writer: W,
}
impl<R: Read, W> Read for AppServerWebSocketDuplex<R, W> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.reader.read(buf)
    }
}
impl<R, W: Write> Write for AppServerWebSocketDuplex<R, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.writer.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}
