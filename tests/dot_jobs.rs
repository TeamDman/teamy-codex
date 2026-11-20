#![cfg(feature = "dot-jobs")]

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::DateTime;
use facet::Facet;
use hmac::Hmac;
use hmac::Mac;
use reqwest::Client;
use reqwest::StatusCode;
use reqwest::header::HeaderMap;
use sha2::Sha256;
use std::env;
use std::fs::File;
use std::fs::{self};
use std::io;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::time::Duration;
use teamy_codex::dot_jobs::DeliveryPhase;
use teamy_codex::dot_jobs::DotJobClient;
use teamy_codex::dot_jobs::DotJobResultRequest;
use teamy_codex::dot_jobs::DotJobServer;
use teamy_codex::dot_jobs::DotJobStatusRequest;
use teamy_codex::dot_jobs::JobId;
use teamy_codex::dot_jobs::JobPhase;
use teamy_codex::dot_jobs::JobResult;
use teamy_codex::dot_jobs::JobStatus;
use teamy_codex::dot_jobs::WebhookDelivery;
use teamy_codex::dot_jobs::WebhookSubscription;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio::process::Command;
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
        let path = env::temp_dir().join(format!("teamy-codex-dot-{}.json", Uuid::new_v4()));
        File::options()
            .write(true)
            .create_new(true)
            .open(&path)
            .expect("create a test subscription file");
        Self(path)
    }
}

impl Drop for SubscriptionFile {
    fn drop(&mut self) {
        drop(fs::remove_file(&self.0));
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

#[derive(Facet)]
struct Empty {}

#[derive(Facet)]
struct RpcRequest<'a, T> {
    jsonrpc: &'a str,
    id: u64,
    method: &'a str,
    params: T,
}

#[derive(Facet)]
struct RpcResponse<T> {
    result: T,
}

#[derive(Facet)]
struct Initialized {
    capabilities: Capabilities,
}

#[derive(Facet)]
struct Capabilities {
    events: Empty,
}

#[derive(Facet)]
struct EventCatalog {
    events: Vec<EventDefinition>,
}

#[derive(Facet)]
struct EventDefinition {
    name: String,
}

#[derive(Facet)]
struct EventSubscription<'a> {
    name: &'a str,
    arguments: Empty,
    delivery: DeliveryDestination<'a>,
}

#[derive(Facet)]
struct DeliveryDestination<'a> {
    mode: &'a str,
    url: &'a str,
    #[facet(skip_serializing_if = Option::is_none)]
    secret: Option<String>,
}

#[derive(Facet)]
struct SubscriptionReceipt {
    id: String,
    #[facet(rename = "refreshBefore")]
    refresh_before: String,
}

#[derive(Facet)]
struct JobEvent {
    #[facet(rename = "eventId")]
    event_id: String,
    name: String,
    data: JobIdentity,
}

#[derive(Facet)]
struct JobIdentity {
    job_id: JobId,
}

#[derive(Facet)]
struct QueuedJobs {
    jobs: Vec<JobIdentity>,
}

#[derive(Facet)]
struct ClaimedJob {
    job_id: JobId,
    prompt: String,
    claim_id: String,
}

#[derive(Facet)]
struct Completion<'a> {
    job_id: &'a JobId,
    claim_id: &'a str,
    reply: &'a str,
}

#[derive(Facet)]
struct ToolArguments<'a, T> {
    name: &'a str,
    arguments: T,
}

#[derive(Facet)]
struct ToolResult<T> {
    #[facet(rename = "isError")]
    is_error: Option<bool>,
    #[facet(rename = "structuredContent")]
    structured_content: Option<T>,
}

fn post_mcp(http: &Client, endpoint: &str, bearer: &str) -> reqwest::RequestBuilder {
    http.post(format!("{endpoint}/mcp"))
        .bearer_auth(bearer)
        .header("Accept", "application/json, text/event-stream")
        .header("Content-Type", "application/json")
}

async fn rpc<'facet, T: Facet<'facet>, R: Facet<'static>>(
    http: &Client,
    endpoint: &str,
    method: &'facet str,
    params: T,
) -> eyre::Result<R> {
    let body = facet_json::to_vec(&RpcRequest {
        jsonrpc: "2.0",
        id: 1,
        method,
        params,
    })?;
    let response = post_mcp(http, endpoint, CONNECTOR)
        .body(body)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let envelope: RpcResponse<R> = facet_json::from_slice(&response)?;
    Ok(envelope.result)
}

async fn call_tool<'facet, T: Facet<'facet>, R: Facet<'static>>(
    http: &Client,
    endpoint: &str,
    name: &'facet str,
    arguments: T,
) -> eyre::Result<ToolResult<R>> {
    rpc(
        http,
        endpoint,
        "tools/call",
        ToolArguments { name, arguments },
    )
    .await
}

async fn subscribe(http: &Client, endpoint: &str) -> eyre::Result<String> {
    let initialize = post_mcp(http, endpoint, CONNECTOR)
        .body(concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","#,
            r#""capabilities":{},"clientInfo":{"name":"local-dot","version":"1"}}}"#
        ))
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let response: RpcResponse<Initialized> = facet_json::from_slice(&initialize)?;
    let Empty {} = response.result.capabilities.events;
    let initialized_notification = post_mcp(http, endpoint, CONNECTOR)
        .body(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
        .send()
        .await?;
    assert_eq!(initialized_notification.status(), StatusCode::ACCEPTED);
    let catalog: EventCatalog = rpc(http, endpoint, "events/list", Empty {}).await?;
    assert_eq!(catalog.events[0].name, EVENT_NAME);

    let subscribed: SubscriptionReceipt = rpc(
        http,
        endpoint,
        "events/subscribe",
        EventSubscription {
            name: EVENT_NAME,
            arguments: Empty {},
            delivery: DeliveryDestination {
                mode: "webhook",
                url: CALLBACK,
                secret: Some("whsec_AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".to_owned()),
            },
        },
    )
    .await?;
    assert!(subscribed.id.starts_with("sub_"));
    let _refresh_before = DateTime::parse_from_rfc3339(&subscribed.refresh_before)?;
    Ok(subscribed.id)
}

fn check_event(event: &DeliveredEvent, subscription_id: &str) -> eyre::Result<JobEvent> {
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
    let event_body: JobEvent = facet_json::from_slice(&event.body)?;
    assert_eq!(event_body.event_id, event.event_id);
    assert_eq!(event_body.name, EVENT_NAME);
    Ok(event_body)
}

async fn assert_claim_denied(http: &Client, endpoint: &str, id: &JobId) -> eyre::Result<()> {
    let body = facet_json::to_vec(&RpcRequest {
        jsonrpc: "2.0",
        id: 1,
        method: "tools/call",
        params: ToolArguments {
            name: "claim_job",
            arguments: JobIdentity { job_id: *id },
        },
    })?;
    for token in [OTHER, CALLER] {
        let denied = post_mcp(http, endpoint, token)
            .body(body.clone())
            .send()
            .await?;
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
    }
    Ok(())
}

struct LoopbackServer {
    endpoint: String,
    shutdown: oneshot::Sender<()>,
    serving: JoinHandle<io::Result<()>>,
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

async fn run_cli<T: Facet<'static>>(
    endpoint: &str,
    args: &[&str],
    prompt: Option<&str>,
) -> eyre::Result<T> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_teamy-codex"));
    command
        .env("TEAMY_DOT_JOBS_URL", endpoint)
        .env("TEAMY_DOT_JOBS_CALLER_TOKEN", CALLER)
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .args(["--debug", "--output-format", "json", "dot-jobs"])
        .args(args);
    let output = timeout(Duration::from_secs(10), async {
        let mut child = command.spawn()?;
        if let Some(prompt) = prompt {
            let mut stdin = child.stdin.take().expect("piped CLI stdin");
            stdin.write_all(prompt.as_bytes()).await?;
        }
        child.wait_with_output().await
    })
    .await??;
    let diagnostics = String::from_utf8_lossy(&output.stderr);
    assert!(!diagnostics.contains(NONCE), "diagnostics leaked job text");
    assert!(
        !diagnostics.contains(CALLER),
        "diagnostics leaked a credential"
    );
    assert!(
        output.status.success(),
        "Dot job command failed: {diagnostics}"
    );
    Ok(facet_json::from_slice(&output.stdout)?)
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
            let status = DotJobStatusRequest { id }.execute(client).await?;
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
    let result = DotJobResultRequest { id }.execute(client).await?;
    assert_eq!(result.id, id);
    assert_eq!(result.reply.as_ref(), NONCE);

    let from_cli: JobResult = run_cli(endpoint, &["result", &id.to_string()], None).await?;
    assert_eq!(from_cli.id, id);
    assert_eq!(from_cli.reply.as_ref(), NONCE);
    Ok(())
}

async fn verify_unsubscribe(http: &Client, endpoint: &str) -> eyre::Result<()> {
    for _ in 0..2 {
        let Empty {} = rpc(
            http,
            endpoint,
            "events/unsubscribe",
            EventSubscription {
                name: EVENT_NAME,
                arguments: Empty {},
                delivery: DeliveryDestination {
                    mode: "webhook",
                    url: CALLBACK,
                    secret: None,
                },
            },
        )
        .await?;
    }
    let denied = http
        .post(format!("{endpoint}/jobs"))
        .bearer_auth(CALLER)
        .header("Content-Type", "application/json")
        .body(r#"{"prompt":"a job after unsubscribing"}"#)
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
    let replayed_event: JobEvent = facet_json::from_slice(&event.body)?;
    let duplicate_claim: ToolResult<ClaimedJob> = call_tool(
        http,
        endpoint,
        "claim_job",
        JobIdentity {
            job_id: replayed_event.data.job_id,
        },
    )
    .await?;
    assert_eq!(duplicate_claim.is_error, Some(true));
    let duplicate_completion: ToolResult<JobIdentity> = call_tool(
        http,
        endpoint,
        "complete_job",
        Completion {
            job_id: &replayed_event.data.job_id,
            claim_id,
            reply: "a second completion must not replace the original",
        },
    )
    .await?;
    assert_eq!(duplicate_completion.is_error, Some(true));
    Ok(())
}

async fn run_connector_work(
    http: &Client,
    endpoint: &str,
    client: &DotJobClient,
    id: &JobId,
    prompt: &str,
) -> eyre::Result<String> {
    let listed: ToolResult<QueuedJobs> =
        call_tool(http, endpoint, "list_queued_jobs", Empty {}).await?;
    assert_eq!(
        &listed.structured_content.expect("queued jobs").jobs[0].job_id,
        id
    );
    let claim: ToolResult<ClaimedJob> =
        call_tool(http, endpoint, "claim_job", JobIdentity { job_id: *id }).await?;
    assert_ne!(claim.is_error, Some(true));
    let claim = claim.structured_content.expect("claimed job");
    assert_eq!(&claim.job_id, id);
    assert_eq!(claim.prompt, prompt);
    let status = DotJobStatusRequest { id: *id };
    assert_eq!(status.execute(client).await?.phase, JobPhase::Claimed);

    let wrong_claim: ToolResult<JobIdentity> = call_tool(
        http,
        endpoint,
        "complete_job",
        Completion {
            job_id: id,
            claim_id: &Uuid::nil().to_string(),
            reply: "must not complete someone else's claim",
        },
    )
    .await?;
    assert_eq!(wrong_claim.is_error, Some(true));
    let status = DotJobStatusRequest { id: *id };
    assert_eq!(status.execute(client).await?.phase, JobPhase::Claimed);

    let complete: ToolResult<JobIdentity> = call_tool(
        http,
        endpoint,
        "complete_job",
        Completion {
            job_id: id,
            claim_id: &claim.claim_id,
            reply: NONCE,
        },
    )
    .await?;
    assert_ne!(complete.is_error, Some(true));
    assert_eq!(
        &complete.structured_content.expect("completed job").job_id,
        id
    );
    Ok(claim.claim_id)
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
    assert!(fs::metadata(&subscriptions.0)?.len() > 0);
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
    let submitted: JobStatus = run_cli(endpoint, &["submit"], Some(&prompt)).await?;
    assert_eq!(submitted.phase, JobPhase::Queued);
    let id = submitted.id;

    let event = timeout(Duration::from_secs(5), events.recv())
        .await?
        .expect("the submitted job emitted an event");
    let event_body = check_event(&event, &subscription_id)?;
    assert_eq!(event_body.data.job_id, id);
    assert!(!String::from_utf8_lossy(&event.body).contains(NONCE));

    assert_claim_denied(&http, endpoint, &id).await?;
    let claim_id =
        run_connector_work(&http, endpoint, &client, &event_body.data.job_id, &prompt).await?;
    replay_event(&http, endpoint, &event, &claim_id).await?;
    verify_result(&http, endpoint, &client, id).await?;
    verify_unsubscribe(&http, endpoint).await?;

    assert_eq!(webhook.verified.load(Ordering::SeqCst), 1);
    loopback.stop().await?;
    Ok(())
}
