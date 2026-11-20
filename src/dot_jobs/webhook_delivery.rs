use super::WebhookSubscription;
use eyre::Result;
use std::pin::Pin;

/// Sends callback verification challenges and signed MCP job events.
pub trait WebhookDelivery: Send + Sync {
    fn verify<'a>(
        &'a self,
        subscription: &'a WebhookSubscription,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;

    fn deliver<'a>(
        &'a self,
        subscription: &'a WebhookSubscription,
        event_id: &'a str,
        body: &'a [u8],
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;
}
