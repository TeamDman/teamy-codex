use super::DeliveryPhase;
use super::JobId;
use super::JobPrompt;
use super::dot_job_server::DotJobServer;
use eyre::Context;
use eyre::ensure;
use std::collections::HashMap;
use std::future::ready;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::PoisonError;
use std::time::Duration;
use std::time::Instant;
use teamy_dot_bridge_protocol::DotExcerptBridge;
use teamy_dot_bridge_protocol::DotExcerptBridgeDispatcher;
use teamy_dot_bridge_protocol::ExcerptState;
use teamy_dot_bridge_protocol::MAX_EXCERPT_BYTES;
use teamy_dot_bridge_protocol::MAX_SESSION_BATCHES;
use teamy_dot_bridge_protocol::Receipt;
use teamy_dot_bridge_protocol::Rejection;
use teamy_dot_bridge_protocol::RelayHello;
use teamy_dot_bridge_protocol::SubmitExcerpt;
use teamy_dot_bridge_protocol::WakeState;
use teamy_dot_bridge_protocol::valid_local_address;
use teamy_dot_bridge_protocol::vox;

const TTL: Duration = Duration::from_mins(5);
const MAX_ACTIVE: usize = 32;

struct Excerpt {
    session: JobId,
    sequence: u32,
    text: Option<JobPrompt>,
    created: Instant,
    delivery: DeliveryPhase,
    fetched: bool,
    subscription: String,
}

impl Excerpt {
    const fn state(&self) -> ExcerptState {
        if self.fetched {
            ExcerptState::Fetched
        } else {
            match self.delivery {
                DeliveryPhase::Pending => ExcerptState::Queued,
                DeliveryPhase::Accepted => ExcerptState::Delivered,
                DeliveryPhase::Failed => ExcerptState::DeliveryFailed,
            }
        }
    }

    fn is_expired(&self) -> bool {
        self.created.elapsed() >= TTL
    }
}

#[derive(Default)]
pub(super) struct Excerpts(Mutex<HashMap<JobId, Excerpt>>);

impl Excerpts {
    fn lock(&self) -> MutexGuard<'_, HashMap<JobId, Excerpt>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn prune_locked(queue: &mut HashMap<JobId, Excerpt>) {
        queue.retain(|_, record| !record.is_expired());
    }

    #[cfg(test)]
    pub(super) fn expire(&self, id: JobId) {
        if let Some(record) = self.lock().get_mut(&id) {
            record.text = None;
        }
    }

    pub(super) fn update(&self, id: JobId, delivered: bool) {
        if let Some(record) = self.lock().get_mut(&id) {
            record.delivery = if delivered {
                DeliveryPhase::Accepted
            } else {
                DeliveryPhase::Failed
            };
        }
    }

    pub(super) fn get(&self, id: JobId, subscription: &str) -> Option<(JobId, u32, JobPrompt)> {
        let mut queue = self.lock();
        Self::prune_locked(&mut queue);
        let record = queue.get_mut(&id)?;
        if record.subscription != subscription {
            return None;
        }
        let text = record.text.clone()?;
        record.fetched = true;
        Some((record.session, record.sequence, text))
    }

    pub(super) fn clear(&self) {
        self.lock().clear();
    }

    fn insert_or_lookup(
        &self,
        id: JobId,
        session: JobId,
        sequence: u32,
        text: JobPrompt,
        subscription: &str,
    ) -> Option<Receipt> {
        let mut queue = self.lock();
        Self::prune_locked(&mut queue);
        if let Some(previous) = queue.get(&id) {
            if previous.subscription != subscription || previous.text.is_none() {
                return Some(Receipt::Rejected(Rejection::NotFound));
            }
            return Some(
                if previous.session == session
                    && previous.sequence == sequence
                    && previous.text.as_ref() == Some(&text)
                {
                    Receipt::Accepted(previous.state())
                } else {
                    Receipt::Rejected(Rejection::Conflict)
                },
            );
        }
        if queue.values().any(|value| {
            value.text.is_some() && value.session == session && value.sequence == sequence
        }) {
            return Some(Receipt::Rejected(Rejection::Conflict));
        }
        if queue.values().filter(|value| value.text.is_some()).count() >= MAX_ACTIVE {
            return Some(Receipt::Rejected(Rejection::Unavailable));
        }
        let _inserted = queue.insert(
            id,
            Excerpt {
                session,
                sequence,
                text: Some(text),
                created: Instant::now(),
                delivery: DeliveryPhase::Pending,
                fetched: false,
                subscription: subscription.to_owned(),
            },
        );
        None
    }
}

/// The Vox listener is enabled only for a dedicated authenticated excerpt daemon.
#[derive(Clone)]
pub(crate) struct ExcerptBridge(pub(crate) DotJobServer);

impl DotExcerptBridge for ExcerptBridge {
    async fn hello(&self) -> Option<RelayHello> {
        let managed = self.0.managed.as_ref()?;
        let wake = managed.wake.state().await;
        Some(RelayHello {
            endpoint: managed.endpoint.clone(),
            protected_pairing: managed.protected_pairing.clone(),
            wake,
            delivery_ready: wake == WakeState::PushReady,
        })
    }

    async fn ensure_wake(&self, pairing: String) -> WakeState {
        if !self.paired(pairing).await {
            return WakeState::Disabled;
        }
        let Some(control) = self.0.managed.as_ref() else {
            return WakeState::Disabled;
        };
        control.wake.start(control.endpoint.clone()).await
    }

    async fn test_wake(&self, pairing: String) -> Option<String> {
        if !self.paired(pairing).await {
            return None;
        }
        self.0.managed.as_ref()?.wake.send().await
    }

    async fn approve_push(&self, pairing: String, marker: String) -> bool {
        if !self.paired(pairing).await {
            return false;
        }
        let Some(managed) = &self.0.managed else {
            return false;
        };
        let Some(push) = &managed.wake.push else {
            return false;
        };
        push.confirm(&managed.wake.queue, &marker).await
    }

    async fn shutdown(&self, pairing: String) -> bool {
        let Some(managed) = self.0.managed.as_ref() else {
            return false;
        };
        if !self.paired(pairing).await {
            return false;
        }
        managed.stop.notify_one();
        true
    }

    fn paired(&self, pairing: String) -> impl Future<Output = bool> {
        ready(self.0.excerpts_enabled() && self.0.excerpt_caller_allowed(&pairing))
    }

    async fn submit_excerpt(&self, pairing: String, excerpt: SubmitExcerpt) -> Receipt {
        if !self.paired(pairing).await {
            return Receipt::Rejected(Rejection::Unpaired);
        }
        if let Some(control) = &self.0.managed {
            let Some(push) = &control.wake.push else {
                return Receipt::Rejected(Rejection::Unavailable);
            };
            if control.wake.state().await != WakeState::PushReady {
                return Receipt::Rejected(Rejection::Unavailable);
            }
            return push.submit(&control.wake.queue, excerpt).await;
        }
        let (Ok(id), Ok(session)) = (excerpt.batch_id.parse(), excerpt.session_id.parse()) else {
            return Receipt::Rejected(Rejection::Invalid);
        };
        if !(1..=MAX_SESSION_BATCHES).contains(&excerpt.sequence)
            || excerpt.text.len() > MAX_EXCERPT_BYTES
        {
            return Receipt::Rejected(Rejection::Invalid);
        }
        let Ok(text) = JobPrompt::try_from(excerpt.text) else {
            return Receipt::Rejected(Rejection::Invalid);
        };
        let subscription = {
            let subscriptions = self.0.subscriptions.lock().await;
            let Some((subscription, _)) = subscriptions.active() else {
                return Receipt::Rejected(Rejection::Unavailable);
            };
            subscription.id.clone()
        };
        if let Some(existing) =
            self.0
                .excerpts
                .insert_or_lookup(id, session, excerpt.sequence, text, &subscription)
        {
            return existing;
        }
        self.0.clone().schedule_delivery(subscription, id);
        Receipt::Accepted(ExcerptState::Queued)
    }

    async fn get_excerpt_status(&self, pairing: String, batch_id: String) -> Receipt {
        if !self.paired(pairing).await {
            return Receipt::Rejected(Rejection::Unpaired);
        }
        if let Some(control) = &self.0.managed {
            let Some(push) = &control.wake.push else {
                return Receipt::Rejected(Rejection::Unavailable);
            };
            return push.status(&batch_id).await;
        }
        let Ok(id) = batch_id.parse() else {
            return Receipt::Rejected(Rejection::Invalid);
        };
        let mut queue = self.0.excerpts.lock();
        Excerpts::prune_locked(&mut queue);
        let Some(record) = queue.get(&id) else {
            return Receipt::Rejected(Rejection::NotFound);
        };
        if record.text.is_none() {
            return Receipt::Rejected(Rejection::NotFound);
        }
        Receipt::Accepted(record.state())
    }
}

pub(crate) async fn serve(endpoint: String, server: DotJobServer) -> eyre::Result<()> {
    ensure!(
        valid_local_address(&endpoint),
        "expected a local Dot Vox address"
    );
    vox::serve(
        endpoint,
        DotExcerptBridgeDispatcher::new(ExcerptBridge(server)),
    )
    .run()
    .await
    .map_err(|error| eyre::eyre!("local Dot excerpt relay stopped: {error:?}"))
    .wrap_err("running local Dot excerpt relay")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dot_jobs::JOB_EVENT;
    use crate::dot_jobs::WebhookDelivery;
    use crate::dot_jobs::WebhookSubscription;
    use crate::dot_jobs::subscription_store::SubscriptionStore;
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use chrono::DateTime;
    use chrono::TimeDelta;
    use chrono::Utc;
    use facet::Facet;
    use reqwest::Client;
    use reqwest::StatusCode;
    use sha2::Digest;
    use sha2::Sha256;
    use std::net::Ipv4Addr;
    use std::pin::Pin;
    use std::str::from_utf8;
    use std::sync::Arc;
    use teamy_dot_bridge_protocol::DotExcerptBridgeClient;
    use tokio::net::TcpListener;
    use tokio::sync::mpsc;
    use tokio::task::JoinHandle;
    use tokio::time::sleep;
    use tokio::time::timeout;
    use uuid::Uuid;

    const WORDS: &str = "Synthetic excerpt fixture for local verification";

    #[derive(Facet)]
    #[facet(deny_unknown_fields)]
    struct Payload {
        job_id: String,
    }

    #[derive(Facet)]
    #[facet(deny_unknown_fields, rename_all = "camelCase")]
    struct Notification {
        event_id: String,
        name: String,
        timestamp: String,
        data: Payload,
        cursor: Option<String>,
    }

    struct MockWebhook(mpsc::UnboundedSender<Vec<u8>>);

    impl WebhookDelivery for MockWebhook {
        fn verify<'a>(
            &'a self,
            _: &'a WebhookSubscription,
        ) -> Pin<Box<dyn Future<Output = eyre::Result<()>> + Send + 'a>> {
            Box::pin(async { Ok(()) })
        }

        fn deliver<'a>(
            &'a self,
            _: &'a WebhookSubscription,
            _: &'a str,
            body: &'a [u8],
        ) -> Pin<Box<dyn Future<Output = eyre::Result<()>> + Send + 'a>> {
            Box::pin(async { Ok(self.0.send(body.to_vec())?) })
        }
    }

    fn read_excerpt_rpc(id: &str) -> String {
        format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"read_excerpt","arguments":{{"job_id":"{id}"}}}}}}"#
        )
    }

    #[test]
    fn expired_excerpts_are_evicted_without_permanent_map_exhaustion() -> eyre::Result<()> {
        let excerpts = Excerpts::default();
        let expired_time = Instant::now()
            .checked_sub(TTL + Duration::from_secs(1))
            .unwrap_or_else(Instant::now);
        let mut map = excerpts.lock();
        for sequence in 1..=300_u32 {
            let id = JobId::new();
            let _inserted = map.insert(
                id,
                Excerpt {
                    session: JobId::new(),
                    sequence,
                    text: Some(JobPrompt::try_from("expired fixture".to_owned())?),
                    created: expired_time,
                    delivery: DeliveryPhase::Accepted,
                    fetched: false,
                    subscription: "sub_test".to_owned(),
                },
            );
        }
        Excerpts::prune_locked(&mut map);
        assert!(map.is_empty());
        Ok(())
    }

    async fn setup_excerpt_fixture() -> eyre::Result<(
        DotJobServer,
        DotExcerptBridgeClient,
        mpsc::UnboundedReceiver<Vec<u8>>,
        JoinHandle<()>,
        String,
        String,
    )> {
        let pair = Uuid::new_v4().simple().to_string();
        let connector = Uuid::new_v4().simple().to_string();
        let nonce = Uuid::new_v4();
        let (write_event, events) = mpsc::unbounded_channel();
        let server = DotJobServer::from_keys(
            Sha256::digest(pair.as_bytes()).into(),
            Sha256::digest(connector.as_bytes()).into(),
            SubscriptionStore::in_memory(),
            Arc::new(MockWebhook(write_event)),
        )
        .with_excerpt_mode();
        let subscription = WebhookSubscription::new(
            nonce.to_string(),
            format!("https://{nonce}.invalid/").parse()?,
            &format!(
                "whsec_{}",
                STANDARD.encode(Uuid::new_v4().simple().to_string())
            ),
        )?;
        server
            .subscriptions
            .lock()
            .await
            .replace(Some((subscription, Utc::now() + TimeDelta::minutes(1))))?;
        #[cfg(windows)]
        let addr = format!(r"local://\\.\pipe\teamy-dot-{nonce}");
        #[cfg(unix)]
        let addr = format!(
            "local://{}/teamy-dot-{nonce}.sock",
            std::env::temp_dir().display()
        );
        assert!(valid_local_address(&addr));
        let service = tokio::spawn({
            let addr = addr.clone();
            let server = server.clone();
            async move {
                let _ = vox::serve(addr, DotExcerptBridgeDispatcher::new(ExcerptBridge(server)))
                    .run()
                    .await;
            }
        });
        let client: DotExcerptBridgeClient = timeout(Duration::from_secs(4), async {
            loop {
                if let Ok(client) = vox::connect_lane(&addr).await {
                    break client;
                }
                sleep(Duration::from_millis(20)).await;
            }
        })
        .await?;
        Ok((server, client, events, service, pair, connector))
    }

    async fn verify_mcp_excerpt_access(
        server: &DotJobServer,
        client: &DotExcerptBridgeClient,
        pair: &str,
        connector: &str,
        item: SubmitExcerpt,
    ) -> eyre::Result<()> {
        let batch_id = item.batch_id.clone();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let endpoint = format!("http://{}/mcp", listener.local_addr()?);
        let router = server.clone().router();
        let http = tokio::spawn(async move { axum::serve(listener, router).await });
        let req = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(2))
            .build()?;
        assert_eq!(
            req.post(&endpoint)
                .body(read_excerpt_rpc(&batch_id))
                .send()
                .await?
                .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            req.post(&endpoint)
                .bearer_auth(pair)
                .body(read_excerpt_rpc(&batch_id))
                .send()
                .await?
                .status(),
            StatusCode::UNAUTHORIZED
        );
        let unknown = req
            .post(&endpoint)
            .bearer_auth(connector)
            .body(read_excerpt_rpc(&Uuid::new_v4().to_string()))
            .send()
            .await?
            .text()
            .await?;
        assert!(!unknown.contains(WORDS) && unknown.contains("\"isError\":true"));
        assert!(
            server
                .excerpts
                .get(batch_id.parse()?, &Uuid::new_v4().to_string())
                .is_none()
        );
        let known = req
            .post(&endpoint)
            .bearer_auth(connector)
            .body(read_excerpt_rpc(&batch_id))
            .send()
            .await?
            .text()
            .await?;
        assert!(known.contains(WORDS));
        assert_eq!(
            client
                .get_excerpt_status(pair.to_owned(), batch_id.clone())
                .await?,
            Receipt::Accepted(ExcerptState::Fetched)
        );
        server.excerpts.expire(batch_id.parse()?);
        let expired = req
            .post(&endpoint)
            .bearer_auth(connector)
            .body(read_excerpt_rpc(&batch_id))
            .send()
            .await?
            .text()
            .await?;
        assert!(!expired.contains(WORDS) && expired.contains("\"isError\":true"));
        assert_eq!(
            client.submit_excerpt(pair.to_owned(), item).await?,
            Receipt::Rejected(Rejection::NotFound)
        );
        http.abort();
        Ok(())
    }

    #[tokio::test]
    async fn local_vox_usermediated_excerpt_round_trip() -> eyre::Result<()> {
        let (server, client, mut events, service, pair, connector) =
            setup_excerpt_fixture().await?;
        let batch_id = Uuid::new_v4().to_string();
        let item = SubmitExcerpt {
            batch_id: batch_id.clone(),
            session_id: Uuid::new_v4().to_string(),
            sequence: 1,
            text: WORDS.to_owned(),
        };
        let wrong = Uuid::new_v4().simple().to_string();
        assert!(!client.paired(wrong.clone()).await?);
        assert!(client.paired(pair.clone()).await?);
        let _ = events.try_recv().unwrap_err();
        assert_eq!(
            client.submit_excerpt(wrong, item.clone()).await?,
            Receipt::Rejected(Rejection::Unpaired)
        );
        assert_eq!(
            client.submit_excerpt(pair.clone(), item.clone()).await?,
            Receipt::Accepted(ExcerptState::Queued)
        );
        let bytes = timeout(Duration::from_secs(2), events.recv())
            .await?
            .expect("one webhook");
        let event = from_utf8(&bytes)?;
        let notification: Notification = facet_json::from_slice(&bytes)?;
        assert_eq!(notification.data.job_id, batch_id);
        assert_eq!(notification.event_id, format!("evt_{batch_id}"));
        assert_eq!(notification.name, JOB_EVENT);
        assert!(notification.cursor.is_none());
        DateTime::parse_from_rfc3339(&notification.timestamp)?;
        assert!(!event.contains(&item.session_id));
        assert!(!event.contains(&pair) && !event.contains(&connector));
        assert!(!event.contains(WORDS));
        assert!(matches!(
            client.submit_excerpt(pair.clone(), item.clone()).await?,
            Receipt::Accepted(_)
        ));
        let _ = timeout(Duration::from_millis(80), events.recv())
            .await
            .unwrap_err();

        verify_mcp_excerpt_access(&server, &client, &pair, &connector, item).await?;
        service.abort();
        Ok(())
    }
}
