use super::synthetic_sender;
use teamy_codex::telemetry::terminal_view::TelemetryCursor;
use teamy_codex::telemetry::terminal_view::detail_update;
use teamy_tracing::telemetry::RecordStore;
use tokio::net::TcpListener;
use tokio::runtime::Builder;
use tokio::task::spawn_blocking;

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
