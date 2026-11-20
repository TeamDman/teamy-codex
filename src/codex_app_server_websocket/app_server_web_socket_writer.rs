use super::MAX_MESSAGE_BYTES;
use super::transport_error;
use std::io;
use std::io::Read;
use std::io::Write;
use std::str::from_utf8;
use std::sync::Arc;
use std::sync::Mutex;
use tungstenite::protocol::Message;
use tungstenite::protocol::WebSocket;

pub(super) struct AppServerWebSocketWriter<S>(pub(super) Arc<Mutex<WebSocket<S>>>);

impl<S: Read + Write> Write for AppServerWebSocketWriter<S> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let text = from_utf8(buf)
            .map_err(|_error| io::Error::other("invalid outgoing app-server UTF-8"))?;
        let text = text.strip_suffix('\n').unwrap_or(text);
        if text.len() > MAX_MESSAGE_BYTES || text.contains(['\n', '\r']) {
            return Err(io::Error::other("invalid outgoing app-server JSON frame"));
        }
        self.0
            .lock()
            .map_err(|_error| transport_error())?
            .send(Message::Text(text.to_owned().into()))
            .map_err(|_error| transport_error())?;
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0
            .lock()
            .map_err(|_error| transport_error())?
            .flush()
            .map_err(|_error| transport_error())
    }
}
