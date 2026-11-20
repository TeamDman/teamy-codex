//! Adapt the daemon's WebSocket-over-proxy transport to bounded JSONL RPC.
mod app_server_protocol_io;
mod app_server_web_socket_duplex;
mod app_server_web_socket_reader;
mod app_server_web_socket_writer;

pub(crate) use app_server_protocol_io::AppServerProtocolIo;
use app_server_web_socket_duplex::AppServerWebSocketDuplex;
use app_server_web_socket_reader::AppServerWebSocketReader;
use app_server_web_socket_writer::AppServerWebSocketWriter;
use std::io::BufReader;
use std::io::Read;
use std::io::Write;
use std::io::{self};
use std::sync::Arc;
use std::sync::Mutex;
use tungstenite::client::client_with_config;
use tungstenite::protocol::WebSocketConfig;

const MAX_MESSAGE_BYTES: usize = 2 * 1024 * 1024;

fn transport_error() -> io::Error {
    // Never expose arbitrary server payloads or headers in diagnostics.
    io::Error::other("app-server WebSocket transport failed")
}

pub(crate) fn connect<R: Read + Send + 'static, W: Write + Send + 'static>(
    reader: R,
    writer: W,
) -> eyre::Result<AppServerProtocolIo> {
    // This URL is only the HTTP upgrade target on already-connected proxy pipes.
    // No TCP connection, authentication grant, or new listener is created here.
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE_BYTES))
        .max_frame_size(Some(MAX_MESSAGE_BYTES));
    let (socket, _) = client_with_config(
        "ws://localhost/",
        AppServerWebSocketDuplex { reader, writer },
        Some(config),
    )
    .map_err(|_error| transport_error())?;
    let socket = Arc::new(Mutex::new(socket));
    Ok((
        Box::new(BufReader::new(AppServerWebSocketReader {
            socket: Arc::clone(&socket),
            pending: io::Cursor::new(Vec::new()),
        })),
        Box::new(AppServerWebSocketWriter(socket)),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::net::TcpStream;
    use std::thread;
    use std::time::Duration;
    use tungstenite::protocol::Message;

    #[test]
    fn websocket_upgrade_text_ping_and_close() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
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
