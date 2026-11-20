use std::io;
use std::io::Write;
use teamy_codex::telemetry::terminal_capture::TerminalCapture;
use tracing_subscriber::fmt::MakeWriter;

struct FlushBroken;
impl Write for FlushBroken {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::other("synthetic flush failure"))
    }
}

#[test]
fn process_logs_are_acknowledged_only_after_delivery() {
    let capture = TerminalCapture::default();
    let mut writer = capture.make_writer();
    write!(writer, "first").unwrap();
    drop(writer);
    let mut writer = capture.make_writer();
    write!(writer, "second").unwrap();
    drop(writer);
    let (records, _) = capture.snapshot().unwrap();
    assert_eq!(records.len(), 2);
    capture.acknowledge(records[0].0).unwrap();
    let mut tail = Vec::new();
    capture.finish(&mut tail).unwrap();
    assert_eq!(tail, b"second");
}

#[test]
fn replay_retains_record_if_flush_fails() {
    let capture = TerminalCapture::default();
    write!(capture.make_writer(), "pending").unwrap();
    capture.finish(FlushBroken).unwrap_err();
    assert_eq!(capture.snapshot().unwrap().0.len(), 1);
    let mut output = Vec::new();
    capture.finish(&mut output).unwrap();
    assert_eq!(output, b"pending");
}

#[test]
fn hidden_console_retains_logs_until_visible() {
    use teamy_codex::telemetry::terminal_view::TerminalState;
    use teamy_codex::telemetry::terminal_view::process_log_batch_limit;
    let capture = TerminalCapture::default();
    write!(capture.make_writer(), "while hidden").unwrap();
    assert_eq!(
        capture
            .snapshot_limit(process_log_batch_limit(TerminalState::Hidden))
            .unwrap()
            .0
            .len(),
        0
    );
    let (pending, _) = capture
        .snapshot_limit(process_log_batch_limit(TerminalState::Visible))
        .unwrap();
    assert_eq!(pending[0].1, "while hidden");
    capture.acknowledge(pending[0].0).unwrap();
    assert_eq!(capture.snapshot().unwrap().0.len(), 0);
}

#[test]
fn process_log_buffer_reports_eviction_and_truncation() {
    let capture = TerminalCapture::default();
    for _ in 0..513 {
        let mut writer = capture.make_writer();
        writer.write_all(b"entry").unwrap();
    }
    let (records, dropped) = capture.snapshot().unwrap();
    assert_eq!((records.len(), dropped), (512, 1));
    let mut writer = capture.make_writer();
    writer.write_all(&vec![b'x'; 9000]).unwrap();
    drop(writer);
    let (records, dropped) = capture.snapshot().unwrap();
    assert_eq!(dropped, 2);
    assert!(records.last().unwrap().1.ends_with(" [log truncated]"));
}
