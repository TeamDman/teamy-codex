use super::SIGNED_AT;
use super::delivered_dot_job_event::DeliveredDotJobEvent;
use std::pin::Pin;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use teamy_codex::dot_jobs::WebhookDelivery;
use teamy_codex::dot_jobs::WebhookSubscription;
use tokio::sync::mpsc;

#[derive(Debug)]
pub(crate) struct DotJobWebhookFixture {
    verified: AtomicUsize,
    events: mpsc::UnboundedSender<DeliveredDotJobEvent>,
}

impl DotJobWebhookFixture {
    pub(crate) fn new(events: mpsc::UnboundedSender<DeliveredDotJobEvent>) -> Self {
        Self {
            verified: AtomicUsize::new(0),
            events,
        }
    }

    pub(crate) fn verification_count(&self) -> usize {
        self.verified.load(Ordering::SeqCst)
    }
}

impl WebhookDelivery for DotJobWebhookFixture {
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
            self.events.send(DeliveredDotJobEvent {
                event_id: event_id.to_owned(),
                body: body.to_vec(),
                headers: subscription.signed_headers(event_id, SIGNED_AT, body)?,
            })?;
            Ok(())
        })
    }
}
