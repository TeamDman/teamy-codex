//! Adapt the daemon's WebSocket-over-proxy transport to bounded JSONL RPC.
use std::io::{self, BufRead, BufReader, Read, Write};
use std::sync::{Arc, Mutex};
use tungstenite::protocol::{Message, WebSocket, WebSocketConfig};

const MAX_MESSAGE_BYTES: usize = 2 * 1024 * 1024;
pub(crate) type ProtocolIo = (Box<dyn BufRead + Send>, Box<dyn Write + Send>);

struct Duplex<R, W> {
    reader: R,
    writer: W,
}
impl<R: Read, W> Read for Duplex<R, W> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.reader.read(buf)
    }
}
impl<R, W: Write> Write for Duplex<R, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.writer.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}

struct Reader<S> {
    socket: Arc<Mutex<WebSocket<S>>>,
    pending: io::Cursor<Vec<u8>>,
}
struct Writer<S>(Arc<Mutex<WebSocket<S>>>);

fn transport_error() -> io::Error {
    // Never expose arbitrary server payloads or headers in diagnostics.
    io::Error::other("app-server WebSocket transport failed")
}

impl<S: Read + Write> Read for Reader<S> {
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

impl<S: Read + Write> Write for Writer<S> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let text = std::str::from_utf8(buf)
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

pub(crate) fn connect<R: Read + Send + 'static, W: Write + Send + 'static>(
    reader: R,
    writer: W,
) -> eyre::Result<ProtocolIo> {
    // This URL is only the HTTP upgrade target on already-connected proxy pipes.
    // No TCP connection, authentication grant, or new listener is created here.
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE_BYTES))
        .max_frame_size(Some(MAX_MESSAGE_BYTES));
    let (socket, _) = tungstenite::client::client_with_config(
        "ws://localhost/",
        Duplex { reader, writer },
        Some(config),
    )
    .map_err(|_error| transport_error())?;
    let socket = Arc::new(Mutex::new(socket));
    Ok((
        Box::new(BufReader::new(Reader {
            socket: Arc::clone(&socket),
            pending: io::Cursor::new(Vec::new()),
        })),
        Box::new(Writer(socket)),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;

    #[test]
    fn websocket_upgrade_text_ping_and_close() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut socket = tungstenite::accept(stream).unwrap();
            assert_eq!(socket.read().unwrap().into_text().unwrap(), "{\"id\":1}");
            socket.send(Message::Ping(vec![1].into())).unwrap();
            socket
                .send(Message::Text("{\"id\":1,\"result\":{}}".into()))
                .unwrap();
            assert!(matches!(socket.read().unwrap(), Message::Pong(_)));
            socket.close(None).unwrap();
        });
        let stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let (mut reader, mut writer) = connect(stream.try_clone().unwrap(), stream).unwrap();
        writer.write_all(b"{\"id\":1}\n").unwrap();
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, "{\"id\":1,\"result\":{}}\n");
        assert_eq!(reader.read_line(&mut String::new()).unwrap(), 0);
        server.join().unwrap();
    }
}
