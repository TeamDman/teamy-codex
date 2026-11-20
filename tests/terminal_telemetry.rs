#![cfg(feature = "telemetry")]

#[path = "../examples/send_synthetic_otel.rs"]
mod synthetic_sender;

use std::io::Write;
use std::io::{self};
use std::str;
use teamy_codex::telemetry::terminal_capture::TerminalCapture;
use teamy_codex::telemetry::terminal_view::TelemetryCursor;
use teamy_codex::telemetry::terminal_view::detail_rows;
use teamy_codex::telemetry::terminal_view::detail_text;
use teamy_codex::telemetry::terminal_view::detail_update;
use teamy_codex::telemetry::terminal_view::event_summary;
use teamy_codex::telemetry::terminal_view::print_above;
use teamy_codex::telemetry::terminal_view::write_event;
use teamy_tracing::telemetry::Attribute;
use teamy_tracing::telemetry::RecordStore;
use teamy_tracing::telemetry::StoreLimits;
use teamy_tracing::telemetry::TelemetryRecord;
use teamy_tracing::telemetry::TelemetryValue;
use tokio::net::TcpListener;
use tokio::runtime::Builder;
use tokio::task::spawn_blocking;
use tracing_subscriber::fmt::MakeWriter;

struct Broken;
impl Write for Broken {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("synthetic sink failure"))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct FlushBroken;
impl Write for FlushBroken {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::other("synthetic flush failure"))
    }
}

fn result_record() -> TelemetryRecord {
    TelemetryRecord {
        event_name: "codex.tool_result".into(),
        attributes: vec![
            Attribute {
                key: "tool_name".into(),
                value: TelemetryValue::String("exec_command".into()),
            },
            Attribute {
                key: "output_truncated".into(),
                value: TelemetryValue::Bool(true),
            },
            Attribute {
                key: "arguments".into(),
                value: TelemetryValue::String(r#"{"cmd":"Get-Date","shell":"powershell"}"#.into()),
            },
        ],
        ..TelemetryRecord::default()
    }
}

#[test]
fn cursor_counts_loss_and_does_not_repeat_records() {
    let mut store = RecordStore::new(StoreLimits {
        max_records: 1,
        max_logical_bytes: 4096,
    });
    assert!(store.push(result_record()));
    assert!(store.push(result_record()));
    let mut cursor = TelemetryCursor::default();
    assert_eq!(cursor.take(&store).len(), 1);
    assert_eq!(
        (
            cursor.missed,
            cursor.results,
            store.stats().upstream_truncated
        ),
        (1, 1, 2)
    );
    assert_eq!(cursor.take(&store).len(), 0);
    assert!(event_summary(&result_record()).contains("output truncated"));
}

#[test]
fn non_tool_events_do_not_claim_an_unknown_tool() {
    let record = TelemetryRecord {
        event_name: "codex.api_request".into(),
        ..TelemetryRecord::default()
    };
    assert_eq!(event_summary(&record), "codex.api_request");
    let record = TelemetryRecord {
        event_name: "codex.tool_result".into(),
        ..TelemetryRecord::default()
    };
    assert_eq!(event_summary(&record), "codex.tool_result · unknown tool");
}

#[test]
fn result_and_decision_summaries_show_only_known_safe_values() {
    let mut record = result_record();
    record.attributes.extend([
        Attribute {
            key: "success".into(),
            value: TelemetryValue::String("false".into()),
        },
        Attribute {
            key: "duration_ms".into(),
            value: TelemetryValue::Integer(123),
        },
    ]);
    let summary = event_summary(&record);
    assert!(summary.contains("failed · 123 ms · output truncated"));
    record
        .attributes
        .iter_mut()
        .find(|item| item.key == "duration_ms")
        .unwrap()
        .value = TelemetryValue::Integer(-1);
    record
        .attributes
        .iter_mut()
        .find(|item| item.key == "success")
        .unwrap()
        .value = TelemetryValue::String("unknown".into());
    let unknown = event_summary(&record);
    assert!(!unknown.contains("failed"));
    assert!(!unknown.contains(" ms"));
    record.event_name = "codex.tool_decision".into();
    record.attributes.push(Attribute {
        key: "decision".into(),
        value: TelemetryValue::String("deny\u{1b}[31m\nnext".into()),
    });
    let decision = event_summary(&record);
    assert!(decision.contains("deny\\u{1b}[31m ⏎ next"));
    assert!(!decision.contains('\u{1b}'));
    assert!(!decision.contains('\n'));
}

#[test]
fn selection_uses_stable_sequence_and_marks_evicted_records() {
    use teamy_codex::telemetry::terminal_navigation::Navigation;
    use teamy_codex::telemetry::terminal_navigation::Screen;
    let mut store = RecordStore::new(StoreLimits {
        max_records: 2,
        max_logical_bytes: 8192,
    });
    assert!(store.push(result_record()));
    assert!(store.push(result_record()));
    let mut navigation = Navigation::default();
    navigation.initialize_selection(store.stats());
    assert_eq!(navigation.selected, Some(2));
    navigation.previous(store.stats());
    assert_eq!(navigation.selected_index(store.stats()), Some(0));
    navigation.enter_detail(store.stats());
    navigation.next(store.stats());
    assert_eq!(navigation.screen, Screen::Detail { scroll: 1 });
    assert!(store.push(result_record()));
    assert_eq!(navigation.selected_index(store.stats()), None);
    assert!(!navigation.back());
    navigation.next(store.stats());
    assert!(navigation.selected_index(store.stats()).is_some());
    assert!(navigation.back());
}

#[test]
fn details_preserve_long_arguments_and_escape_controls() {
    let mut record = result_record();
    record.attributes.push(Attribute {
        key: "output".into(),
        value: TelemetryValue::String(format!("{}\u{1b}\u{202e}\tend", "x".repeat(10_000))),
    });
    let text = detail_text(&record);
    assert!(text.contains("Get-Date"));
    assert!(text.contains("output_truncated"));
    assert!(text.contains("\\u{1b}\\u{202e}"));
    assert!(!text.contains('\u{1b}'));
    let rows = detail_rows(&text, 30);
    assert!(rows.len() > 300);
    assert!(rows.iter().any(|line| line.contains("\\tend")));
}

#[test]
fn powershell_preview_preserves_raw_data_and_does_not_guess_an_implicit_shell() {
    use teamy_codex::telemetry::FieldValue;
    use teamy_codex::telemetry::ShellKind;
    use teamy_codex::telemetry::command_detail;
    use teamy_codex::telemetry::from_telemetry_record;
    let mut record = result_record();
    record.resource_attributes.push(Attribute {
        key: "service.instance.id".into(),
        value: TelemetryValue::String("producer".into()),
    });
    record.attributes.extend([
        Attribute {
            key: "conversation.id".into(),
            value: TelemetryValue::String("session".into()),
        },
        Attribute {
            key: "call_id".into(),
            value: TelemetryValue::String("call".into()),
        },
        Attribute {
            key: "unknown".into(),
            value: TelemetryValue::Array(vec![
                TelemetryValue::Integer(42),
                TelemetryValue::Bytes(vec![1, 2]),
            ]),
        },
        Attribute {
            key: "output".into(),
            value: TelemetryValue::String("synthetic\u{1b}[31m".into()),
        },
    ]);
    let event = from_telemetry_record(&record);
    assert_eq!(
        (
            event.source.as_deref(),
            event.session.as_deref(),
            event.call_id.as_deref()
        ),
        (Some("producer"), Some("session"), Some("call"))
    );
    assert_eq!(
        event.field("unknown"),
        Some(&FieldValue::Array(vec![
            FieldValue::Integer(42),
            FieldValue::Bytes(vec![1, 2])
        ]))
    );
    assert!(matches!(
        command_detail(&event).shell,
        ShellKind::PowerShell(_)
    ));
    let text = detail_text(&record);
    assert!(text.contains("Command:\nGet-Date"));
    assert!(text.contains("Shell: PowerShell (powershell)"));
    assert!(text.contains("Sender reports output was truncated"));
    assert!(text.contains("synthetic\\u{1b}[31m"));
    assert!(text.contains("Complete record (including unknown fields)"));
    assert!(!text.contains('\u{1b}'));
    record
        .attributes
        .iter_mut()
        .find(|item| item.key == "arguments")
        .unwrap()
        .value = TelemetryValue::String(r#"{"cmd":"Write-Output 1"}"#.into());
    assert!(detail_text(&record).contains("Shell: unknown or implicit"));
    record
        .attributes
        .iter_mut()
        .find(|item| item.key == "arguments")
        .unwrap()
        .value = TelemetryValue::String("not json".into());
    let malformed = detail_text(&record);
    assert!(malformed.contains("Arguments:\nnot json"));
    assert!(!malformed.contains("Command:\n"));
}

#[test]
fn string_truncation_flag_is_supported_without_claiming_complete_output() {
    let mut record = result_record();
    record
        .attributes
        .iter_mut()
        .find(|item| item.key == "output_truncated")
        .unwrap()
        .value = TelemetryValue::String("true".into());
    assert!(event_summary(&record).contains("output truncated"));
    assert!(detail_text(&record).contains("Sender reports output was truncated"));
    record
        .attributes
        .iter_mut()
        .find(|item| item.key == "output_truncated")
        .unwrap()
        .value = TelemetryValue::String("false".into());
    assert!(!detail_text(&record).contains("Sender reports output was truncated"));
    assert!(!detail_text(&record).contains("complete output"));
}

#[test]
fn adapted_tool_records_correlate_without_inventing_a_source() {
    use teamy_codex::telemetry::Correlation;
    use teamy_codex::telemetry::correlate;
    use teamy_codex::telemetry::from_telemetry_record;
    let mut result = result_record();
    result.attributes.extend([
        Attribute {
            key: "conversation.id".into(),
            value: TelemetryValue::String("synthetic-session".into()),
        },
        Attribute {
            key: "call_id".into(),
            value: TelemetryValue::String("synthetic-call".into()),
        },
    ]);
    let mut decision = result.clone();
    decision.event_name = "codex.tool_decision".into();
    let events = [
        from_telemetry_record(&result),
        from_telemetry_record(&decision),
    ];
    let rows = correlate(&events);
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].decision, rows[0].result, rows[0].correlation),
        (Some(1), Some(0), Correlation::SourceUnknown)
    );
    let duplicated = [events[0].clone(), events[0].clone(), events[1].clone()];
    assert!(
        correlate(&duplicated)
            .iter()
            .all(|row| row.correlation == Correlation::Ambiguous)
    );
}

#[test]
fn detail_correlation_updates_after_late_result_and_keeps_uncertainty_visible() {
    use teamy_codex::telemetry::Correlation;
    use teamy_codex::telemetry::terminal_view::detail_cache;
    let mut store = RecordStore::new(StoreLimits {
        max_records: 8,
        max_logical_bytes: 32768,
    });
    let mut decision = result_record();
    decision.event_name = "codex.tool_decision".into();
    decision.attributes.extend([
        Attribute {
            key: "conversation.id".into(),
            value: TelemetryValue::String("synthetic-session".into()),
        },
        Attribute {
            key: "call_id".into(),
            value: TelemetryValue::String("synthetic-call".into()),
        },
    ]);
    assert!(store.push(decision.clone()));
    let (selected, related, link) = detail_update(&store, 1, 80, None).unwrap();
    assert_eq!(link.unwrap().correlation, Correlation::Unmatched);
    let mut cache = detail_cache(1, 80, store.stats(), &selected, related.as_ref(), link);
    assert!(
        cache
            .rows
            .iter()
            .any(|row| row.contains("unmatched in retained history"))
    );
    let mut result = decision.clone();
    result.event_name = "codex.tool_result".into();
    assert!(store.push(result.clone()));
    let (selected, related, link) = detail_update(&store, 1, 80, Some(&mut cache)).unwrap();
    assert_eq!(link.unwrap().correlation, Correlation::SourceUnknown);
    assert_eq!(link.unwrap().related, Some(2));
    cache = detail_cache(1, 80, store.stats(), &selected, related.as_ref(), link);
    let text = cache.rows.join("\n");
    assert!(text.contains("producer source unknown"));
    assert!(text.contains("Related codex.tool_result"));
    assert!(text.contains("Command:"));
    assert!(store.push(TelemetryRecord {
        event_name: "other".into(),
        ..TelemetryRecord::default()
    }));
    assert!(detail_update(&store, 1, 80, Some(&mut cache)).is_none());
    assert_eq!(cache.version, store.stats().accepted);
    assert!(store.push(result));
    let (selected, related, link) = detail_update(&store, 1, 80, Some(&mut cache)).unwrap();
    assert_eq!(link.unwrap().correlation, Correlation::Ambiguous);
    assert!(related.is_none());
    let ambiguous = detail_cache(1, 80, store.stats(), &selected, None, link)
        .rows
        .join("\n");
    assert!(ambiguous.contains("ambiguous: duplicate"));
    assert!(!ambiguous.contains("Related codex.tool_result"));
}

#[test]
fn detail_correlation_requires_identity_and_does_not_cross_sources() {
    use teamy_codex::telemetry::Correlation;
    use teamy_codex::telemetry::terminal_view::tool_link;
    let mut store = RecordStore::new(StoreLimits {
        max_records: 2,
        max_logical_bytes: 8192,
    });
    assert!(store.push(result_record()));
    assert_eq!(
        tool_link(&store, 0).unwrap().correlation,
        Correlation::MissingIdentity
    );
    let mut result = result_record();
    result.attributes.extend([
        Attribute {
            key: "conversation.id".into(),
            value: TelemetryValue::String("session".into()),
        },
        Attribute {
            key: "call_id".into(),
            value: TelemetryValue::String("call".into()),
        },
    ]);
    result.resource_attributes.push(Attribute {
        key: "service.instance.id".into(),
        value: TelemetryValue::String("one".into()),
    });
    let mut decision = result.clone();
    decision.event_name = "codex.tool_decision".into();
    let mut exact = RecordStore::new(StoreLimits {
        max_records: 2,
        max_logical_bytes: 8192,
    });
    assert!(exact.push(result.clone()));
    assert!(exact.push(decision.clone()));
    assert_eq!(
        tool_link(&exact, 0).unwrap().correlation,
        Correlation::Exact
    );
    assert_eq!(tool_link(&exact, 0).unwrap().related, Some(2));
    decision.resource_attributes[0].value = TelemetryValue::String("two".into());
    assert!(store.push(result));
    assert!(store.push(decision));
    assert_eq!(
        tool_link(&store, 0).unwrap().correlation,
        Correlation::Unmatched
    );
    assert_eq!(
        tool_link(&store, 1).unwrap().correlation,
        Correlation::Unmatched
    );
    assert!(detail_update(&store, 1, 80, None).is_none());
}

#[test]
fn release_shaped_event_name_attribute_and_string_fields_render() {
    let record = TelemetryRecord {
        event_name: "event codex-rs/otel/src/events/shared.rs:123".into(),
        attributes: vec![
            Attribute {
                key: "event.name".into(),
                value: TelemetryValue::String("codex.tool_result".into()),
            },
            Attribute {
                key: "tool_name".into(),
                value: TelemetryValue::String("exec_command".into()),
            },
            Attribute {
                key: "arguments".into(),
                value: TelemetryValue::String(
                    r#"{"cmd":"Write-Output 'synthetic'","shell":"powershell"}"#.into(),
                ),
            },
            Attribute {
                key: "success".into(),
                value: TelemetryValue::String("true".into()),
            },
            Attribute {
                key: "duration_ms".into(),
                value: TelemetryValue::String("42".into()),
            },
            Attribute {
                key: "output_truncated".into(),
                value: TelemetryValue::Bool(false),
            },
            Attribute {
                key: "output".into(),
                value: TelemetryValue::String("synthetic".into()),
            },
        ],
        ..TelemetryRecord::default()
    };
    assert!(event_summary(&record).contains("codex.tool_result · exec_command · success · 42 ms"));
    let detail = detail_text(&record);
    assert!(detail.contains("Command:\nWrite-Output 'synthetic'"));
    assert!(detail.contains("Shell: PowerShell (powershell)"));
    assert!(detail.contains("Output preview:\nsynthetic"));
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

#[test]
fn loopback_receiver_accepts_synthetic_protobuf_and_shuts_down() {
    use std::sync::Arc;
    use std::sync::Mutex;
    use teamy_codex::telemetry::Correlation;
    use teamy_codex::telemetry::terminal_view::detail_cache;
    use teamy_tracing::telemetry::otlp_http::Receiver;
    use teamy_tracing::telemetry::otlp_http::ReceiverLimits;
    let runtime = Builder::new_current_thread().enable_all().build().unwrap();
    runtime.block_on(async {
        let store = Arc::new(Mutex::new(RecordStore::default()));
        let receiver = Receiver::bind_loopback(0, ReceiverLimits::default(), Arc::clone(&store))
            .await
            .unwrap();
        let address = receiver.address();
        assert!(address.ip().is_loopback());
        spawn_blocking(move || synthetic_sender::send(address.port()))
            .await
            .unwrap()
            .unwrap();
        let mut cursor = TelemetryCursor::default();
        let text = {
            let store_guard = store.lock().unwrap();
            assert_eq!(cursor.take(&store_guard).len(), 2);
            assert_eq!((cursor.results, cursor.decisions), (1, 1));
            let (selected, related, link) = detail_update(&store_guard, 1, 100, None).unwrap();
            assert_eq!(link.unwrap().correlation, Correlation::SourceUnknown);
            detail_cache(
                1,
                100,
                store_guard.stats(),
                &selected,
                related.as_ref(),
                link,
            )
            .rows
            .join("\n")
        };
        assert!(text.contains("Write-Output 'synthetic'"));
        assert!(text.contains("Shell: PowerShell (powershell)"));
        assert!(text.contains("Related codex.tool_decision"));
        assert!(text.contains("producer source unknown"));
        receiver.shutdown().await.unwrap();
        let listener = TcpListener::bind(address).await.unwrap();
        drop(listener);
    });
}
