#![cfg(feature = "dot-jobs")]
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "This test checks external JSON-RPC envelopes and exact webhook bytes."
)]

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hmac::Hmac;
use hmac::Mac;
use reqwest::Client;
use reqwest::StatusCode;
use reqwest::header::HeaderMap;
use serde_json::Value;
use serde_json::json;
use sha2::Sha256;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::time::Duration;
use teamy_codex::dot_jobs::DeliveryPhase;
use teamy_codex::dot_jobs::DotJobClient;
use teamy_codex::dot_jobs::DotJobServer;
use teamy_codex::dot_jobs::JobId;
use teamy_codex::dot_jobs::JobPhase;
use teamy_codex::dot_jobs::WebhookDelivery;
use teamy_codex::dot_jobs::WebhookSubscription;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::timeout;
use uuid::Uuid;

const CALLER: &str = "local-test-caller-token-0123456789";
const CONNECTOR: &str = "local-test-connector-token-0123456789";
const OTHER: &str = "local-test-unrecognized-token-0123456789";
const NONCE: &str = "dot-local-nonce-a8714563";
const SIGNED_AT: i64 = 1_800_000_000;
const EVENT_NAME: &str = "dot_job.queued";
const CALLBACK: &str = "https://receiver.example.test/event";

struct SubscriptionFile(PathBuf);

impl SubscriptionFile {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("teamy-codex-dot-{}.json", Uuid::new_v4()));
        std::fs::File::options()
            .write(true)
            .create_new(true)
            .open(&path)
            .expect("create a test subscription file");
        Self(path)
    }
}

impl Drop for SubscriptionFile {
    fn drop(&mut self) {
        drop(std::fs::remove_file(&self.0));
    }
}

#[derive(Debug)]
struct DeliveredEvent {
    event_id: String,
    body: Vec<u8>,
    headers: HeaderMap,
}

#[derive(Debug)]
struct LocalWebhook {
    verified: AtomicUsize,
    events: mpsc::UnboundedSender<DeliveredEvent>,
}

impl WebhookDelivery for LocalWebhook {
    fn verify<'a>(
        &'a self,
        _subscription: &'a WebhookSubscription,
    ) -> Pin<Box<dyn Future<Output = eyre::Result<()>> + Send + 'a>> {
        Box::pin(async move {
            self.verified.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
    }

    fn deliver<'a>(
        &'a self,
        subscription: &'a WebhookSubscription,
        event_id: &'a str,
        body: &'a [u8],
    ) -> Pin<Box<dyn Future<Output = eyre::Result<()>> + Send + 'a>> {
        Box::pin(async move {
            self.events.send(DeliveredEvent {
                event_id: event_id.to_owned(),
                body: body.to_vec(),
                headers: subscription.signed_headers(event_id, SIGNED_AT, body)?,
            })?;
            Ok(())
        })
    }
}

async fn rpc(http: &Client, endpoint: &str, method: &str, params: Value) -> Value {
    http.post(format!("{endpoint}/mcp"))
        .bearer_auth(CONNECTOR)
        .header("Accept", "application/json, text/event-stream")
        .json(&json!({"jsonrpc":"2.0", "id":1, "method":method, "params":params}))
        .send()
        .await
        .expect("send an authenticated MCP request")
        .error_for_status()
        .expect("authenticated MCP request succeeds")
        .json()
        .await
        .expect("MCP response is JSON")
}

async fn call_tool(http: &Client, endpoint: &str, name: &str, arguments: Value) -> Value {
    let response = rpc(
        http,
        endpoint,
        "tools/call",
        json!({
            "name": name,
            "arguments": arguments,
        }),
    )
    .await;
    assert!(response["error"].is_null(), "{response}");
    response["result"].clone()
}

async fn subscribe(http: &Client, endpoint: &str) -> eyre::Result<String> {
    let initialized = rpc(
        http,
        endpoint,
        "initialize",
        json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": {"name": "local-dot", "version": "1"},
        }),
    )
    .await;
    assert_eq!(initialized["result"]["capabilities"]["events"], json!({}));
    let initialized_notification = http
        .post(format!("{endpoint}/mcp"))
        .bearer_auth(CONNECTOR)
        .header("Accept", "application/json, text/event-stream")
        .json(&json!({"jsonrpc":"2.0", "method":"notifications/initialized"}))
        .send()
        .await?;
    assert_eq!(initialized_notification.status(), StatusCode::ACCEPTED);
    let catalog = rpc(http, endpoint, "events/list", json!({})).await;
    assert_eq!(catalog["result"]["events"][0]["name"], EVENT_NAME);

    let subscription_params = json!({
        "name": EVENT_NAME,
        "arguments": {},
        "delivery": {
            "mode": "webhook",
            "url": CALLBACK,
            "secret": "whsec_AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="
        }
    });
    let subscribed = rpc(http, endpoint, "events/subscribe", subscription_params).await;
    assert!(subscribed["result"]["id"].is_string(), "{subscribed}");
    assert!(subscribed["result"]["refreshBefore"].is_string());
    Ok(subscribed["result"]["id"]
        .as_str()
        .expect("subscription id")
        .to_owned())
}

fn check_event(event: &DeliveredEvent, subscription_id: &str) -> eyre::Result<Value> {
    assert_eq!(event.headers["webhook-id"], event.event_id);
    assert_eq!(event.headers["webhook-timestamp"], SIGNED_AT.to_string());
    assert_eq!(
        event.headers["x-mcp-subscription-id"].to_str()?,
        subscription_id
    );
    let signature = event.headers["webhook-signature"]
        .to_str()?
        .strip_prefix("v1,")
        .expect("Standard Webhooks version");
    let mut mac = Hmac::<Sha256>::new_from_slice(&[0; 32]).expect("32-byte test key");
    mac.update(format!("{}.{SIGNED_AT}.", event.event_id).as_bytes());
    mac.update(&event.body);
    mac.verify_slice(&STANDARD.decode(signature)?)
        .expect("valid signature over the delivered bytes");
    let event_body: Value = serde_json::from_slice(&event.body)?;
    assert_eq!(event_body["eventId"], event.event_id);
    assert_eq!(event_body["name"], EVENT_NAME);
    Ok(event_body)
}

async fn assert_claim_denied(http: &Client, endpoint: &str, job_id: &str) -> eyre::Result<()> {
    for token in [OTHER, CALLER] {
        let denied = http
            .post(format!("{endpoint}/mcp"))
            .bearer_auth(token)
            .json(&json!({
                "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": "claim_job", "arguments": {"job_id": job_id}}
            }))
            .send()
            .await?;
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
    }
    Ok(())
}

struct LoopbackServer {
    endpoint: String,
    shutdown: oneshot::Sender<()>,
    serving: JoinHandle<std::io::Result<()>>,
}

impl LoopbackServer {
    async fn start(server: DotJobServer) -> eyre::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let endpoint = format!("http://{}", listener.local_addr()?);
        let (shutdown, shutdown_signal) = oneshot::channel();
        let serving = tokio::spawn(async move {
            axum::serve(listener, server.router())
                .with_graceful_shutdown(async move {
                    drop(shutdown_signal.await);
                })
                .await
        });
        Ok(Self {
            endpoint,
            shutdown,
            serving,
        })
    }

    async fn stop(self) -> eyre::Result<()> {
        self.shutdown.send(()).expect("signal shutdown");
        timeout(Duration::from_secs(5), self.serving).await???;
        Ok(())
    }
}

async fn verify_result(
    http: &Client,
    endpoint: &str,
    client: &DotJobClient,
    id: JobId,
) -> eyre::Result<()> {
    for token in [OTHER, CONNECTOR] {
        let denied = http
            .get(format!("{endpoint}/jobs/{id}/result"))
            .bearer_auth(token)
            .send()
            .await?;
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
    }
    let status = timeout(Duration::from_secs(5), async {
        loop {
            let status = client.status(id).await?;
            if status.delivery != DeliveryPhase::Pending {
                return Ok::<_, eyre::Report>(status);
            }
        }
    })
    .await??;
    assert_eq!(status.phase, JobPhase::Completed);
    assert_eq!(status.delivery, DeliveryPhase::Accepted);
    assert!(status.delivery_elapsed_ms.is_some());
    let claim_elapsed = status.claim_elapsed_ms.expect("claimed elapsed time");
    let completion_elapsed = status
        .completion_elapsed_ms
        .expect("completed elapsed time");
    assert!(completion_elapsed >= claim_elapsed);
    let result = client.result(id).await?;
    assert_eq!(result.id, id);
    assert_eq!(result.reply, NONCE);
    Ok(())
}

async fn verify_unsubscribe(http: &Client, endpoint: &str) -> eyre::Result<()> {
    let params = json!({
        "name": EVENT_NAME,
        "arguments": {},
        "delivery": {"mode": "webhook", "url": CALLBACK}
    });
    for _ in 0..2 {
        let removed = rpc(http, endpoint, "events/unsubscribe", params.clone()).await;
        assert_eq!(removed["result"], json!({}));
    }
    let denied = http
        .post(format!("{endpoint}/jobs"))
        .bearer_auth(CALLER)
        .json(&json!({"prompt": "a job after unsubscribing"}))
        .send()
        .await?;
    assert_eq!(denied.status(), StatusCode::SERVICE_UNAVAILABLE);
    Ok(())
}

async fn replay_event(
    http: &Client,
    endpoint: &str,
    event: &DeliveredEvent,
    claim_id: &str,
) -> eyre::Result<()> {
    // A receiver may process identical bytes again after a delivery retry.
    let replayed_event: Value = serde_json::from_slice(&event.body)?;
    let replayed_job = &replayed_event["data"]["job_id"];
    let duplicate_claim =
        call_tool(http, endpoint, "claim_job", json!({"job_id": replayed_job})).await;
    assert_eq!(duplicate_claim["isError"], true);
    let duplicate_completion = call_tool(
        http,
        endpoint,
        "complete_job",
        json!({
            "job_id": replayed_job,
            "claim_id": claim_id,
            "reply": "a second completion must not replace the original"
        }),
    )
    .await;
    assert_eq!(duplicate_completion["isError"], true);
    Ok(())
}

#[tokio::test]
async fn dot_job_round_trip_rejects_duplicate_work_and_unauthorized_access() -> eyre::Result<()> {
    let subscriptions = SubscriptionFile::new();
    let (event_sender, mut events) = mpsc::unbounded_channel();
    let webhook = Arc::new(LocalWebhook {
        verified: AtomicUsize::new(0),
        events: event_sender,
    });
    let server = DotJobServer::new(
        CALLER,
        CONNECTOR,
        subscriptions.0.clone(),
        Arc::<LocalWebhook>::clone(&webhook),
    )?;
    let loopback = LoopbackServer::start(server).await?;
    let http = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()?;

    let subscription_id = subscribe(&http, &loopback.endpoint).await?;
    assert_eq!(webhook.verified.load(Ordering::SeqCst), 1);
    assert!(std::fs::metadata(&subscriptions.0)?.len() > 0);
    loopback.stop().await?;

    // Restart with the existing subscription and the same webhook receiver.
    let server = DotJobServer::new(
        CALLER,
        CONNECTOR,
        subscriptions.0.clone(),
        Arc::<LocalWebhook>::clone(&webhook),
    )?;
    let loopback = LoopbackServer::start(server).await?;
    let endpoint = &loopback.endpoint;
    let client = DotJobClient::new(endpoint, CALLER)?;

    let prompt = format!("Echo this nonce exactly: {NONCE}");
    let submitted = client.submit(&prompt).await?;
    assert_eq!(submitted.phase, JobPhase::Queued);
    let id = submitted.id;
    let job_id = id.to_string();

    let event = timeout(Duration::from_secs(5), events.recv())
        .await?
        .expect("the submitted job emitted an event");
    let event_body = check_event(&event, &subscription_id)?;
    assert_eq!(event_body["data"]["job_id"], job_id);
    assert!(!String::from_utf8_lossy(&event.body).contains(NONCE));

    assert_claim_denied(&http, endpoint, &job_id).await?;

    let listed = call_tool(&http, endpoint, "list_queued_jobs", json!({})).await;
    assert_eq!(listed["structuredContent"]["jobs"][0]["job_id"], job_id);
    let delivered_job = event_body["data"]["job_id"].clone();
    let claim = call_tool(
        &http,
        endpoint,
        "claim_job",
        json!({"job_id": delivered_job}),
    )
    .await;
    assert_ne!(claim["isError"], true);
    assert_eq!(claim["structuredContent"]["job_id"], job_id);
    assert_eq!(claim["structuredContent"]["prompt"], prompt);
    assert_eq!(client.status(id).await?.phase, JobPhase::Claimed);
    let claim_id = claim["structuredContent"]["claim_id"]
        .as_str()
        .expect("claim identity");

    let wrong_claim = call_tool(
        &http,
        endpoint,
        "complete_job",
        json!({
            "job_id": delivered_job,
            "claim_id": Uuid::nil().to_string(),
            "reply": "must not complete someone else's claim"
        }),
    )
    .await;
    assert_eq!(wrong_claim["isError"], true);
    assert_eq!(client.status(id).await?.phase, JobPhase::Claimed);

    let complete = call_tool(
        &http,
        endpoint,
        "complete_job",
        json!({
            "job_id": delivered_job,
            "claim_id": claim_id,
            "reply": NONCE
        }),
    )
    .await;
    assert_ne!(complete["isError"], true, "{complete}");

    replay_event(&http, endpoint, &event, claim_id).await?;
    verify_result(&http, endpoint, &client, id).await?;
    verify_unsubscribe(&http, endpoint).await?;

    assert_eq!(webhook.verified.load(Ordering::SeqCst), 1);
    loopback.stop().await?;
    Ok(())
}
