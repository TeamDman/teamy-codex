// Test-side representations of the MCP contract stay independent of the server wire models.
mod caller;
mod connector;
mod delivered_dot_job_event;
mod dot_job_loopback_server;
mod dot_job_subscription_file;
mod dot_job_webhook_fixture;
mod mcp_endpoint;
mod subscriptions;
mod wire;

pub(crate) use caller::run_cli;
pub(crate) use caller::verify_result;
pub(crate) use connector::assert_claim_denied;
pub(crate) use connector::replay_event;
pub(crate) use connector::run_connector_work;
pub(crate) use dot_job_loopback_server::DotJobLoopbackServer;
pub(crate) use dot_job_subscription_file::DotJobSubscriptionFile;
pub(crate) use dot_job_webhook_fixture::DotJobWebhookFixture;
pub(crate) use subscriptions::subscribe;
pub(crate) use subscriptions::verify_unsubscribe;

pub(crate) const CALLER: &str = "local-test-caller-token-0123456789";
pub(crate) const CONNECTOR: &str = "local-test-connector-token-0123456789";
const OTHER: &str = "local-test-unrecognized-token-0123456789";
pub(crate) const NONCE: &str = "dot-local-nonce-a8714563";
const SIGNED_AT: i64 = 1_800_000_000;
const EVENT_NAME: &str = "dot_job.queued";
const CALLBACK: &str = "https://receiver.example.test/event";
