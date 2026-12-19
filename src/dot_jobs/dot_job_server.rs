use super::DeliveryPhase;
use super::JOB_EVENT;
use super::JobId;
use super::JobPhase;
use super::JobPrompt;
use super::JobReply;
use super::JobResult;
use super::JobStatus;
use super::SubmitDotJobRequest;
use super::WebhookDelivery;
use super::claim_id::ClaimId;
use super::job_record::JobRecord;
use super::json_response;
use super::mcp;
use super::server_mode::ServerMode;
use super::subscription_store::SubscriptionStore;
use axum::Router;
use axum::body::Bytes;
use axum::extract::DefaultBodyLimit;
use axum::extract::Path;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::routing::post;
use chrono::Utc;
use eyre::Result;
use eyre::bail;
use sha2::Digest;
use sha2::Sha256;
use std::collections::HashMap;
use std::fmt::Debug;
use std::fmt::Formatter;
use std::fmt::{self};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::PoisonError;
use std::time::Duration;
use subtle::ConstantTimeEq;
use tokio::sync::Mutex as AsyncMutex;
use tokio::sync::oneshot;
use tokio::time::timeout;
use uuid::Uuid;

const MAX_JOBS: usize = 32;
const SYNTHETIC_WAKE_TIMEOUT: Duration = Duration::from_secs(45);

/// Job service with separate caller and connector credentials. Job bodies stay in memory.
#[derive(Clone)]
pub struct DotJobServer {
    pub(super) subscriptions: Arc<AsyncMutex<SubscriptionStore>>,
    pub(super) webhook: Arc<dyn WebhookDelivery>,
    pub(super) excerpts: Arc<super::excerpt_bridge::Excerpts>,
    pub(super) managed: Option<Arc<super::lifecycle::Control>>,
    mode: ServerMode,
    jobs: Arc<Mutex<HashMap<JobId, JobRecord>>>,
    caller_key: [u8; 32],
    connector_key: [u8; 32],
}

impl Debug for DotJobServer {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("DotJobServer")
            .field("mode", &self.mode)
            .finish_non_exhaustive()
    }
}

impl DotJobServer {
    /// Load a subscription file in an operator-protected directory and configure both roles.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid credentials or unreadable subscription state.
    pub fn new(
        caller_token: &str,
        connector_token: &str,
        subscriptions_file: PathBuf,
        webhook: Arc<dyn WebhookDelivery>,
    ) -> Result<Self> {
        if [caller_token, connector_token].iter().any(|token| {
            !(32..=512).contains(&token.len()) || !token.bytes().all(|byte| byte.is_ascii_graphic())
        }) {
            bail!(
                "Dot jobs requires two separate credentials of 32 to 512 printable ASCII characters"
            );
        }
        let caller_key: [u8; 32] = Sha256::digest(caller_token).into();
        let connector_key: [u8; 32] = Sha256::digest(connector_token).into();
        if bool::from(caller_key.ct_eq(&connector_key)) {
            bail!("Dot jobs caller and connector credentials must differ");
        }
        Ok(Self::from_keys(
            caller_key,
            connector_key,
            SubscriptionStore::load(subscriptions_file)?,
            webhook,
        ))
    }

    pub(super) fn from_keys(
        caller_key: [u8; 32],
        connector_key: [u8; 32],
        store: SubscriptionStore,
        webhook: Arc<dyn WebhookDelivery>,
    ) -> Self {
        Self {
            managed: None,
            subscriptions: Arc::new(AsyncMutex::new(store)),
            webhook,
            jobs: Arc::default(),
            excerpts: Arc::default(),
            mode: ServerMode::Jobs,
            caller_key,
            connector_key,
        }
    }

    pub(super) fn local_only(pairing: &str, control: Arc<super::lifecycle::Control>) -> Self {
        // The managed local service binds no HTTP listener and has no connector
        // credential or subscription. A private, unreachable connector key also
        // prevents accidental admission if the router is constructed later.
        let mut server = Self::from_keys(
            Sha256::digest(pairing).into(),
            Sha256::digest(Uuid::new_v4().as_bytes()).into(),
            SubscriptionStore::in_memory(),
            Arc::new(super::HttpsWebhookDelivery),
        )
        .with_excerpt_mode();
        server.managed = Some(control);
        server
    }

    // A physically separate queue: no shared subscriptions, excerpts, or
    // caller routes. There is no input field for the event data.
    pub(super) fn wake_only(webhook: Arc<dyn WebhookDelivery>) -> Self {
        let mut server = Self::from_keys(
            Sha256::digest(Uuid::new_v4().as_bytes()).into(),
            Sha256::digest(Uuid::new_v4().as_bytes()).into(),
            SubscriptionStore::in_memory(),
            webhook,
        );
        server.mode = ServerMode::SyntheticWake;
        server
    }

    pub(super) fn voice_push_only(webhook: Arc<dyn WebhookDelivery>) -> Self {
        let mut server = Self::from_keys(
            Sha256::digest(Uuid::new_v4().as_bytes()).into(),
            Sha256::digest(Uuid::new_v4().as_bytes()).into(),
            SubscriptionStore::in_memory(),
            webhook,
        );
        server.mode = ServerMode::VoicePush;
        server
    }

    pub(super) const fn mode(&self) -> ServerMode {
        self.mode
    }

    pub(super) async fn send_synthetic(&self) -> Option<String> {
        if !self.mode.is_synthetic_wake() {
            return None;
        }
        let subscription = self.subscriptions.lock().await.active()?.0.id.clone();
        let id = JobId::new();
        let prompt = JobPrompt::try_from("Synthetic Dot wake".to_owned()).ok()?;
        if !self.queue_synthetic_job(id, prompt) {
            return None;
        }
        let (done_tx, done_rx) = oneshot::channel();
        self.clone()
            .schedule_delivery_with_notify(subscription, id, Some(done_tx));
        match timeout(SYNTHETIC_WAKE_TIMEOUT, done_rx).await {
            Ok(Ok(true)) => Some(id.to_string()),
            Ok(Ok(false) | Err(_)) => None,
            Err(elapsed) => {
                tracing::warn!(job_id = %id, %elapsed, "timed out waiting for synthetic wake webhook delivery");
                None
            }
        }
    }

    fn queue_synthetic_job(&self, id: JobId, prompt: JobPrompt) -> bool {
        let mut jobs = self.jobs();
        if jobs
            .values()
            .any(|item| item.status.delivery == DeliveryPhase::Pending)
        {
            return false;
        }
        jobs.clear();
        let _inserted = jobs.insert(id, JobRecord::new(id, prompt));
        true
    }

    #[must_use]
    pub(crate) const fn with_excerpt_mode(mut self) -> Self {
        self.mode = ServerMode::Excerpts;
        self
    }

    #[must_use]
    pub(crate) const fn excerpts_enabled(&self) -> bool {
        self.mode.is_excerpts()
    }

    pub(super) fn excerpt_caller_allowed(&self, token: &str) -> bool {
        bool::from(Sha256::digest(token).as_slice().ct_eq(&self.caller_key))
    }

    /// Create the authenticated job and Streamable HTTP MCP routes.
    pub fn router(&self) -> Router {
        if self.mode.is_tunnel_mcp_only() {
            return Router::new()
                .route("/mcp", post(mcp::handle))
                .layer(DefaultBodyLimit::max(16 * 1024))
                .with_state(self.clone());
        }
        Router::new()
            .route("/jobs", post(Self::submit))
            .route("/jobs/{id}", get(Self::status))
            .route("/jobs/{id}/result", get(Self::result))
            .route("/mcp", post(mcp::handle))
            .layer(DefaultBodyLimit::max(256 * 1024))
            .with_state(self.clone())
    }

    pub(super) fn connector_allowed(&self, headers: &HeaderMap) -> bool {
        !headers.contains_key(header::ORIGIN)
            && (self.mode.is_tunnel_mcp_only() || Self::authorized(headers, &self.connector_key))
    }

    fn authorized(headers: &HeaderMap, expected: &[u8; 32]) -> bool {
        let mut values = headers.get_all(header::AUTHORIZATION).iter();
        let Some(token) = values
            .next()
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
        else {
            return false;
        };
        values.next().is_none() && bool::from(Sha256::digest(token).as_slice().ct_eq(expected))
    }

    fn jobs(&self) -> MutexGuard<'_, HashMap<JobId, JobRecord>> {
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn submit(
        State(server): State<Self>,
        headers: HeaderMap,
        body: Bytes,
    ) -> impl IntoResponse {
        if !server.mode.is_jobs() || !Self::authorized(&headers, &server.caller_key) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        let Ok(SubmitDotJobRequest { prompt }) = facet_json::from_slice(&body) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let subscription_id = {
            let subscriptions = server.subscriptions.lock().await;
            let Some((subscription, _)) = subscriptions.active() else {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            };
            subscription.id.clone()
        };
        let id = JobId::new();
        let record = JobRecord::new(id, prompt);
        let status = record.status;
        {
            let mut jobs = server.jobs();
            if jobs.len() >= MAX_JOBS {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
            let _inserted = jobs.insert(id, record);
        }
        server.schedule_delivery(subscription_id, id);
        json_response(StatusCode::CREATED, &status)
    }

    pub(super) fn schedule_delivery(self, subscription_id: String, id: JobId) {
        self.schedule_delivery_with_notify(subscription_id, id, None);
    }

    fn schedule_delivery_with_notify(
        self,
        subscription_id: String,
        id: JobId,
        notify: Option<oneshot::Sender<bool>>,
    ) {
        let server = self;
        let event_id = format!("evt_{id}");
        let event = mcp::JobEvent {
            event_id: event_id.clone(),
            name: JOB_EVENT,
            timestamp: Utc::now().to_rfc3339(),
            data: mcp::JobReference { job_id: id },
            cursor: None,
        };
        tokio::spawn(async move {
            let subscription = {
                let subscriptions = server.subscriptions.lock().await;
                subscriptions
                    .active()
                    .filter(|(current, _)| current.id == subscription_id)
                    .map(|(current, expires)| {
                        (current.clone(), expires, subscriptions.removal_signal())
                    })
            };
            let delivered = match (subscription, facet_json::to_vec(&event)) {
                (Some((sub, expires, mut removed)), Ok(bytes)) => {
                    let remaining = (expires - Utc::now()).to_std().unwrap_or_default();
                    tokio::select! {
                        biased;
                        _ = removed.changed() => {
                            tracing::info!(job_id = %id, "Dot webhook delivery aborted because subscription was removed");
                            false
                        }
                        result = timeout(remaining, server.webhook.deliver(&sub, &event_id, &bytes)) => {
                            match result {
                                Ok(Ok(())) => true,
                                Ok(Err(error)) => {
                                    tracing::warn!(job_id = %id, %error, "Dot webhook delivery failed");
                                    false
                                }
                                Err(elapsed) => {
                                    tracing::warn!(job_id = %id, %elapsed, "Dot webhook delivery timed out");
                                    false
                                }
                            }
                        }
                    }
                }
                (None, _) => {
                    tracing::warn!(job_id = %id, "Dot webhook delivery skipped because subscription is no longer active");
                    false
                }
                (_, Err(error)) => {
                    tracing::warn!(job_id = %id, %error, "could not encode Dot webhook event");
                    false
                }
            };
            if server.mode.is_excerpts() {
                server.excerpts.update(id, delivered);
                tracing::info!(job_id = %id, delivered, "Dot excerpt webhook delivery finished");
            }
            if let Some(job) = server.jobs().get_mut(&id) {
                job.status.delivery = if delivered {
                    DeliveryPhase::Accepted
                } else {
                    DeliveryPhase::Failed
                };
                job.status.delivery_elapsed_ms = Some(job.elapsed_ms());
                tracing::info!(job_id = %id, delivered, elapsed_ms = job.elapsed_ms(), "Dot webhook delivery finished");
            }
            if let Some(tx) = notify {
                let _ignored = tx.send(delivered);
            }
        });
    }

    #[expect(
        clippy::unused_async,
        clippy::unused_async_trait_impl,
        reason = "Axum requires async route handlers"
    )]
    async fn status(
        State(server): State<Self>,
        headers: HeaderMap,
        Path(id): Path<String>,
    ) -> impl IntoResponse {
        if !server.mode.is_jobs() || !Self::authorized(&headers, &server.caller_key) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        let Ok(id) = id.parse() else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        server.job_status(id).map_or_else(
            || StatusCode::NOT_FOUND.into_response(),
            |status| json_response(StatusCode::OK, &status),
        )
    }

    fn job_status(&self, id: JobId) -> Option<JobStatus> {
        self.jobs().get(&id).map(|job| job.status)
    }

    #[expect(
        clippy::unused_async,
        clippy::unused_async_trait_impl,
        reason = "Axum requires async route handlers"
    )]
    async fn result(
        State(server): State<Self>,
        headers: HeaderMap,
        Path(id): Path<String>,
    ) -> impl IntoResponse {
        if !server.mode.is_jobs() || !Self::authorized(&headers, &server.caller_key) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        let Ok(id) = id.parse() else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let jobs = server.jobs();
        let Some(job) = jobs.get(&id) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        match &job.reply {
            Some(reply) => json_response(
                StatusCode::OK,
                &JobResult {
                    id,
                    reply: reply.clone(),
                },
            ),
            None => StatusCode::CONFLICT.into_response(),
        }
    }

    pub(super) fn queued_jobs(&self) -> Vec<JobId> {
        self.jobs()
            .values()
            .filter(|job| job.status.phase == JobPhase::Queued)
            .map(|job| job.status.id)
            .collect()
    }

    pub(super) fn claim(&self, id: JobId) -> Result<(ClaimId, JobPrompt), &'static str> {
        let mut jobs = self.jobs();
        let job = jobs.get_mut(&id).ok_or("Unknown job")?;
        if job.status.phase != JobPhase::Queued {
            return Err("Job is no longer queued");
        }

        let elapsed_ms = job.elapsed_ms();
        let claim = ClaimId::new();
        let prompt = job.prompt.take().ok_or("Job has no prompt")?;
        job.claim = Some(claim);
        job.status.phase = JobPhase::Claimed;
        job.status.claim_elapsed_ms = Some(elapsed_ms);
        tracing::info!(job_id = %id, elapsed_ms, "Dot job claimed");
        Ok((claim, prompt))
    }

    pub(super) fn complete(
        &self,
        id: JobId,
        claim: ClaimId,
        reply: JobReply,
    ) -> Result<(), &'static str> {
        let mut jobs = self.jobs();
        let job = jobs.get_mut(&id).ok_or("Unknown job")?;
        if job.status.phase != JobPhase::Claimed || job.claim != Some(claim) {
            return Err("Job is not held by this claim");
        }

        let elapsed_ms = job.elapsed_ms();
        job.reply = Some(reply);
        job.claim = None;
        job.status.phase = JobPhase::Completed;
        job.status.completion_elapsed_ms = Some(elapsed_ms);
        tracing::info!(job_id = %id, elapsed_ms, "Dot job completed");
        Ok(())
    }
}
