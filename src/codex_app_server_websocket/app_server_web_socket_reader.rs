use super::transport_error;
use std::io;
use std::io::Read;
use std::io::Write;
use std::sync::Arc;
use std::sync::Mutex;
use tungstenite::protocol::Message;
use tungstenite::protocol::WebSocket;

pub(super) struct AppServerWebSocketReader<S> {
    pub(super) socket: Arc<Mutex<WebSocket<S>>>,
    pub(super) pending: io::Cursor<Vec<u8>>,
}
impl<S: Read + Write> Read for AppServerWebSocketReader<S> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            let count = self.pending.read(buf)?;
            if count != 0 {
                return Ok(count);
            }
            let mut socket = self.socket.lock().map_err(|_error| transport_error())?;
            match socket.read().map_err(|_error| transport_error())? {
                Message::Text(text) => {
                    if text.contains(['\n', '\r']) {
                        return Err(io::Error::other(
                            "app-server WebSocket JSON must be one line",
                        ));
                    }
                    let mut frame = text.as_bytes().to_vec();
                    frame.push(b'\n');
                    self.pending = io::Cursor::new(frame);
                }
                Message::Ping(_) => socket.flush().map_err(|_error| transport_error())?,
                Message::Pong(_) => {}
                Message::Close(_) => {
                    let _ = socket.flush();
                    return Ok(0);
                }
                Message::Binary(_) | Message::Frame(_) => {
                    return Err(io::Error::other(
                        "expected app-server WebSocket text message",
                    ));
                }
            }
        }
    }
}
