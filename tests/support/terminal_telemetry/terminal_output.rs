use super::result_record;
use std::io;
use std::io::Write;
use std::str;
use teamy_codex::telemetry::terminal_view::print_above;
use teamy_codex::telemetry::terminal_view::write_event;
use teamy_tracing::telemetry::TelemetryRecord;

struct Broken;
impl Write for Broken {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("synthetic sink failure"))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn event_file_is_facet_ndjson_and_returns_write_failures() {
    let record = result_record();
    let mut bytes = Vec::new();
    write_event(&mut bytes, &record).unwrap();
    assert_eq!(bytes.last(), Some(&b'\n'));
    let decoded: TelemetryRecord = facet_json::from_str(str::from_utf8(&bytes).unwrap()).unwrap();
    assert_eq!(decoded, record);
    assert!(write_event(Broken, &record).is_err());
}

#[test]
fn inline_backend_inserts_safe_log_above_view() {
    use ratatui::Terminal;
    use ratatui::TerminalOptions;
    use ratatui::Viewport;
    use ratatui::backend::TestBackend;
    use ratatui::widgets::Paragraph;
    let mut terminal = Terminal::with_options(
        TestBackend::new(48, 8),
        TerminalOptions {
            viewport: Viewport::Inline(3),
        },
    )
    .unwrap();
    terminal
        .draw(|frame| frame.render_widget(Paragraph::new("overview"), frame.area()))
        .unwrap();
    print_above(&mut terminal, "log\u{1b}[31m line").unwrap();
    terminal
        .draw(|frame| frame.render_widget(Paragraph::new("overview"), frame.area()))
        .unwrap();
    let buffer = terminal.backend().buffer();
    let visible = (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(visible.contains("log\\u{1b}[31m line"));
    assert!(visible.contains("overview"));
}
