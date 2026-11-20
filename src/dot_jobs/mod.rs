//! A dedicated MCP Events job queue for a single authenticated Dot connector.

mod delivery_phase;
mod dot_job_client;
mod dot_job_server;
mod https_webhook_delivery;
mod job_id;
mod job_phase;
mod job_record;
mod job_result;
mod job_status;
mod mcp;
mod subscription_store;
mod webhook_delivery;
mod webhook_subscription;

pub use delivery_phase::DeliveryPhase;
pub use dot_job_client::DotJobClient;
pub use dot_job_server::DotJobServer;
pub use https_webhook_delivery::HttpsWebhookDelivery;
pub use job_id::JobId;
pub use job_phase::JobPhase;
pub use job_result::JobResult;
pub use job_status::JobStatus;
pub use webhook_delivery::WebhookDelivery;
pub use webhook_subscription::WebhookSubscription;

pub(super) const MAX_JOB_TEXT_BYTES: usize = 32 * 1024;
const JOB_EVENT: &str = "dot_job.queued";
