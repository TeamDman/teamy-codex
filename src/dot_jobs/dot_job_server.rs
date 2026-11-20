use super::job_record::JobRecord;
use super::mcp;
use super::subscription_store::SubscriptionStore;
use super::{
    DeliveryPhase, JOB_EVENT, JobId, JobPhase, JobResult, JobStatus, MAX_JOB_TEXT_BYTES,
    WebhookDelivery,
};
use axum::Json;
use axum::Router;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use chrono::Utc;
use eyre::{Result, bail};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fmt::{self, Debug, Formatter};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use subtle::ConstantTimeEq;
use tokio::sync::Mutex as AsyncMutex;
use uuid::Uuid;

const MAX_JOBS: usize = 32;

/// Job service with separate caller and connector credentials. Job bodies stay in memory.
#[derive(Clone)]
pub struct DotJobServer {
    pub(super) subscriptions: Arc<AsyncMutex<SubscriptionStore>>,
    pub(super) webhook: Arc<dyn WebhookDelivery>,
    jobs: Arc<Mutex<HashMap<JobId, JobRecord>>>,
    caller_key: [u8; 32],
    connector_key: [u8; 32],
}

impl Debug for DotJobServer {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("DotJobServer").finish_non_exhaustive()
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
        Ok(Self {
            subscriptions: Arc::new(AsyncMutex::new(SubscriptionStore::load(
                subscriptions_file,
            )?)),
            webhook,
            jobs: Arc::default(),
            caller_key,
            connector_key,
        })
    }

    /// Create the authenticated job and Streamable HTTP MCP routes.
    pub fn router(&self) -> Router {
        Router::new()
            .route("/jobs", post(Self::submit))
            .route("/jobs/{id}", get(Self::status))
            .route("/jobs/{id}/result", get(Self::result))
            .route("/mcp", post(mcp::handle))
            .layer(DefaultBodyLimit::max(256 * 1024))
            .with_state(self.clone())
    }

    pub(super) fn connector_allowed(&self, headers: &HeaderMap) -> bool {
        !headers.contains_key(header::ORIGIN) && Self::authorized(headers, &self.connector_key)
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
        self.jobs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    #[expect(
        clippy::disallowed_macros,
        clippy::disallowed_methods,
        reason = "The job trigger and webhook are JSON at the HTTP boundary"
    )]
    async fn submit(
        State(server): State<Self>,
        headers: HeaderMap,
        body: axum::body::Bytes,
    ) -> impl IntoResponse {
        if !Self::authorized(&headers, &server.caller_key) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        let Ok(request) = serde_json::from_slice::<Value>(&body) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let Some(prompt) = request
            .get("prompt")
            .and_then(Value::as_str)
            .filter(|text| !text.trim().is_empty() && text.len() <= MAX_JOB_TEXT_BYTES)
        else {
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
        let record = JobRecord::new(id, prompt.to_owned());
        let status = record.status;
        {
            let mut jobs = server.jobs();
            if jobs.len() >= MAX_JOBS {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
            let _inserted = jobs.insert(id, record);
        }
        let event_id = format!("evt_{id}");
        let event = json!({
            "eventId": event_id,
            "name": JOB_EVENT,
            "timestamp": Utc::now().to_rfc3339(),
            "data": {"job_id": id},
            "cursor": null
        });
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
            let delivered = match (subscription, serde_json::to_vec(&event)) {
                (Some((sub, expires, mut removed)), Ok(bytes)) => {
                    let remaining = (expires - Utc::now()).to_std().unwrap_or_default();
                    tokio::select! {
                        biased;
                        _ = removed.changed() => false,
                        result = tokio::time::timeout(remaining, server.webhook.deliver(&sub, &event_id, &bytes)) => {
                            result.is_ok_and(|sent| sent.is_ok())
                        }
                    }
                }
                _ => false,
            };
            if let Some(job) = server.jobs().get_mut(&id) {
                job.status.delivery = if delivered {
                    DeliveryPhase::Accepted
                } else {
                    DeliveryPhase::Failed
                };
                job.status.delivery_elapsed_ms = Some(job.elapsed_ms());
                tracing::info!(job_id = %id, delivered, elapsed_ms = job.elapsed_ms(), "Dot webhook delivery finished");
            }
        });
        (StatusCode::CREATED, Json(status)).into_response()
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
        if !Self::authorized(&headers, &server.caller_key) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        let Ok(id) = id.parse() else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        server.job_status(id).map_or_else(
            || StatusCode::NOT_FOUND.into_response(),
            |status| Json(status).into_response(),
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
        if !Self::authorized(&headers, &server.caller_key) {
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
            Some(reply) => Json(JobResult {
                id,
                reply: reply.clone(),
            })
            .into_response(),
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

    pub(super) fn claim(&self, id: JobId) -> Result<(Uuid, String), &'static str> {
        let mut jobs = self.jobs();
        let job = jobs.get_mut(&id).ok_or("Unknown job")?;
        if job.status.phase != JobPhase::Queued {
            return Err("Job is no longer queued");
        }

        let elapsed_ms = job.elapsed_ms();
        let claim = Uuid::new_v4();
        job.claim = Some(claim);
        job.status.phase = JobPhase::Claimed;
        job.status.claim_elapsed_ms = Some(elapsed_ms);
        tracing::info!(job_id = %id, elapsed_ms, "Dot job claimed");
        Ok((claim, std::mem::take(&mut job.prompt)))
    }

    pub(super) fn complete(&self, id: JobId, claim: Uuid, reply: &str) -> Result<(), &'static str> {
        if reply.len() > MAX_JOB_TEXT_BYTES {
            return Err("Reply exceeds the job size limit");
        }
        let mut jobs = self.jobs();
        let job = jobs.get_mut(&id).ok_or("Unknown job")?;
        if job.status.phase != JobPhase::Claimed || job.claim != Some(claim) {
            return Err("Job is not held by this claim");
        }

        let elapsed_ms = job.elapsed_ms();
        job.reply = Some(reply.to_owned());
        job.claim = None;
        job.status.phase = JobPhase::Completed;
        job.status.completion_elapsed_ms = Some(elapsed_ms);
        tracing::info!(job_id = %id, elapsed_ms, "Dot job completed");
        Ok(())
    }
}
