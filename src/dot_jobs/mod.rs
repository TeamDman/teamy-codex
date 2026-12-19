//! A dedicated MCP Events job queue for a single authenticated Dot connector.

mod claim_id;
mod delivery_phase;
mod dot_job_client;
mod dot_job_result_request;
mod dot_job_server;
mod dot_job_status_request;
pub(crate) mod excerpt_bridge;
mod https_webhook_delivery;
mod job_id;
mod job_phase;
mod job_prompt;
mod job_record;
mod job_reply;
mod job_result;
mod job_status;
pub(crate) mod lifecycle;
mod mcp;
mod push;
mod server_mode;
mod stored_subscription;
mod submit_dot_job_request;
mod subscription_store;
mod verification_challenge;
mod verification_response;
mod wake;
pub(crate) mod wake_settings;
mod webhook_delivery;
mod webhook_subscription;

use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::IntoResponse;
use axum::response::Response;
pub use delivery_phase::DeliveryPhase;
pub use dot_job_client::DotJobClient;
pub use dot_job_result_request::DotJobResultRequest;
pub use dot_job_server::DotJobServer;
pub use dot_job_status_request::DotJobStatusRequest;
use facet::Facet;
pub use https_webhook_delivery::HttpsWebhookDelivery;
pub use job_id::JobId;
pub use job_phase::JobPhase;
pub use job_prompt::JobPrompt;
pub use job_reply::JobReply;
pub use job_result::JobResult;
pub use job_status::JobStatus;
pub use submit_dot_job_request::SubmitDotJobRequest;
pub use webhook_delivery::WebhookDelivery;
pub use webhook_subscription::WebhookSubscription;

pub(super) const MAX_JOB_TEXT_BYTES: usize = 32 * 1024;
const JOB_EVENT: &str = "dot_job.queued";

fn json_response<'a>(status: StatusCode, value: &impl Facet<'a>) -> Response {
    match facet_json::to_vec(value) {
        Ok(body) => (status, [(CONTENT_TYPE, "application/json")], body).into_response(),
        Err(error) => {
            tracing::warn!(%error, "could not encode Dot jobs HTTP JSON response");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
