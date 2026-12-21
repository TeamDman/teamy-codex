//! Private, outbound-only events. There is no reader, retrievable queue or caller text route.

use super::DotJobServer;
use super::JOB_EVENT;
use chrono::Utc;
use facet::Facet;
use facet_json::RawJson;
use sha2::Digest;
use sha2::Sha256;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;
use teamy_dot_bridge_protocol::ExcerptState;
use teamy_dot_bridge_protocol::MAX_EXCERPT_BYTES;
use teamy_dot_bridge_protocol::Receipt;
use teamy_dot_bridge_protocol::Rejection;
use teamy_dot_bridge_protocol::SubmitExcerpt;
use teamy_dot_bridge_protocol::managed;
use tokio::sync::Mutex;
use tokio::time::timeout;
use uuid::Uuid;

const SEEN_RETENTION: Duration = Duration::from_secs(3600);
const MAX_SEEN_RECORDS: usize = 4096;

pub(super) const EVENTS: RawJson<'static> = RawJson::new(
    r#"{
 "events":[{"name":"dot_job.queued","description":"Direct delivery of a finalized, explicitly shared microphone message or a synthetic routing check.",
 "delivery":["webhook"],"inputSchema":{"type":"object","properties":{},"additionalProperties":false},
 "payloadSchema":{"type":"object","properties":{"kind":{"type":"string","enum":["voice","check"]},"message_id":{"type":"string","format":"uuid"},"session":{"type":"string","format":"uuid"},"sequence":{"type":"integer","minimum":0},"text":{"type":"string","maxLength":2048}},"additionalProperties":false,"required":["kind","message_id","session","sequence","text"]}}]
}"#,
);

#[derive(Facet)]
#[facet(rename_all = "camelCase")]
struct PushEvent<'a> {
    event_id: String,
    name: &'static str,
    timestamp: String,
    data: Body<'a>,
    cursor: Option<String>,
}

#[derive(Facet)]
struct Body<'a> {
    kind: &'static str,
    message_id: &'a str,
    session: &'a str,
    sequence: u32,
    text: &'a str,
}

struct Candidate {
    recipient: String,
    marker: Uuid,
    since: Instant,
}

struct Seen {
    session: Uuid,
    seq: u32,
    hash: [u8; 32],
    at: Instant,
    state: ExcerptState,
}

pub(super) struct Push {
    dir: PathBuf,
    verified_recipient: Mutex<Option<String>>,
    candidate: Mutex<Option<Candidate>>,
    seen: Mutex<HashMap<Uuid, Seen>>,
}

impl Push {
    pub fn new(dir: PathBuf) -> Self {
        let initial_recipient = if dir.join("inline").is_file() && dir.join("wake.json").is_file() {
            fs::read_to_string(dir.join("recipient"))
                .ok()
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        } else {
            None
        };
        Self {
            dir,
            verified_recipient: Mutex::new(initial_recipient),
            candidate: Mutex::new(None),
            seen: Mutex::new(HashMap::new()),
        }
    }

    pub async fn verified(&self, id: &str) -> bool {
        self.verified_recipient
            .lock()
            .await
            .as_deref()
            .is_some_and(|saved| saved == id)
    }

    #[cfg(test)]
    pub(super) async fn expire_test_receipt(&self) {
        let mut slot = self.candidate.lock().await;
        slot.as_mut().expect("pending test receipt").since -= Duration::from_secs(300);
    }

    // Confirmation is typed locally from a test receipt in the intended room.
    // Only the non-secret callback fingerprint survives the owner's lifetime.
    pub async fn confirm(&self, queue: &DotJobServer, marker: &str) -> bool {
        let Ok(code) = Uuid::parse_str(marker) else {
            return false;
        };
        let active_id = {
            let store = queue.subscriptions.lock().await;
            let Some((sub, _)) = store.active() else {
                return false;
            };
            sub.id.clone()
        };
        let mut slot = self.candidate.lock().await;
        if !slot.as_ref().is_some_and(|candidate| {
            candidate.recipient == active_id
                && candidate.marker == code
                && candidate.since.elapsed() < Duration::from_secs(300)
        }) {
            return false;
        }
        *slot = None;
        drop(slot);
        if let Err(error) = managed::replace(&self.dir.join("recipient"), active_id.as_bytes()) {
            tracing::warn!(%error, "could not persist verified Dot voice push recipient");
            return false;
        }
        *self.verified_recipient.lock().await = Some(active_id);
        true
    }

    pub async fn check(&self, queue: &DotJobServer) -> Option<String> {
        let recipient = queue.subscriptions.lock().await.active()?.0.id.clone();
        let id = Uuid::new_v4().to_string();
        let marker = Uuid::new_v4();
        let text = format!("Synthetic Dot delivery check. Marker {marker}");
        let session = Uuid::new_v4().to_string();
        let body = Body {
            kind: "check",
            message_id: &id,
            session: &session,
            sequence: 0,
            text: &text,
        };
        *self.candidate.lock().await = Some(Candidate {
            recipient: recipient.clone(),
            marker,
            since: Instant::now(),
        });
        Self::post(queue, &recipient, body).await.then_some(id)
    }

    async fn post(queue: &DotJobServer, recipient: &str, data: Body<'_>) -> bool {
        let (target, expires, mut removed) = {
            let store = queue.subscriptions.lock().await;
            let Some((sub, expires)) = store.active() else {
                tracing::warn!("Dot voice push skipped because no subscription is active");
                return false;
            };
            if !queue.mode().is_voice_push() || sub.id != recipient {
                tracing::warn!("Dot voice push skipped due to mode or recipient mismatch");
                return false;
            }
            (sub.clone(), expires, store.removal_signal())
        };
        let now = Utc::now();
        let event_id = format!("evt_{}", data.message_id);
        let event = PushEvent {
            event_id: event_id.clone(),
            name: JOB_EVENT,
            timestamp: now.to_rfc3339(),
            data,
            cursor: None,
        };
        let bytes = match facet_json::to_vec(&event) {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::warn!(%event_id, %error, "could not encode Dot voice push event");
                return false;
            }
        };
        let budget = (expires - now)
            .to_std()
            .unwrap_or_default()
            .min(Duration::from_secs(38));
        tokio::select! {
            biased;
            _ = removed.changed() => {
                tracing::info!(%event_id, "Dot voice push aborted because subscription was removed");
                false
            }
            result = timeout(budget, queue.webhook.deliver(&target, &event_id, &bytes)) => {
                match result {
                    Ok(Ok(())) => true,
                    Ok(Err(error)) => {
                        tracing::warn!(%event_id, %error, "Dot voice push webhook delivery failed");
                        false
                    }
                    Err(elapsed) => {
                        tracing::warn!(%event_id, %elapsed, "Dot voice push webhook delivery timed out");
                        false
                    }
                }
            }
        }
    }

    pub async fn submit(&self, queue: &DotJobServer, item: SubmitExcerpt) -> Receipt {
        let (Ok(id), Ok(session)) = (
            managed::parse_id(&item.batch_id),
            managed::parse_id(&item.session_id),
        ) else {
            return Receipt::Rejected(Rejection::Invalid);
        };
        // Voice push accepts any positive u32 sequence while preserving the 2,048-byte limit.
        if item.text.trim().is_empty() || item.text.len() > MAX_EXCERPT_BYTES || item.sequence == 0
        {
            return Receipt::Rejected(Rejection::Invalid);
        }
        let Some(recipient) = queue
            .subscriptions
            .lock()
            .await
            .active()
            .map(|(sub, _)| sub.id.clone())
        else {
            return Receipt::Rejected(Rejection::Unavailable);
        };
        if !self.verified(&recipient).await {
            return Receipt::Rejected(Rejection::Unavailable);
        }
        let hash: [u8; 32] = Sha256::digest(item.text.as_bytes()).into();
        if let Some(existing) = self.reserve_seen(id, session, item.sequence, hash).await {
            return existing;
        }
        let body = Body {
            kind: "voice",
            message_id: &item.batch_id,
            session: &item.session_id,
            sequence: item.sequence,
            text: &item.text,
        };
        let state = if Self::post(queue, &recipient, body).await {
            ExcerptState::Delivered
        } else {
            ExcerptState::DeliveryFailed
        };
        if let Some(record) = self.seen.lock().await.get_mut(&id) {
            record.state = state;
        }
        Receipt::Accepted(state)
    }

    async fn reserve_seen(
        &self,
        id: Uuid,
        session: Uuid,
        sequence: u32,
        hash: [u8; 32],
    ) -> Option<Receipt> {
        let mut seen = self.seen.lock().await;
        seen.retain(|_, record| record.at.elapsed() < SEEN_RETENTION);
        if let Some(record) = seen.get(&id) {
            return Some(
                if record.session == session && record.seq == sequence && record.hash == hash {
                    Receipt::Accepted(record.state)
                } else {
                    Receipt::Rejected(Rejection::Conflict)
                },
            );
        }
        if seen
            .values()
            .any(|record| record.session == session && record.seq == sequence)
        {
            return Some(Receipt::Rejected(Rejection::Conflict));
        }
        if seen.len() >= MAX_SEEN_RECORDS {
            // Keep memory bounded while allowing continuous runs beyond 4,096 messages/hour:
            // evict the oldest completed record rather than hard-stalling healthy dictation.
            let oldest_completed = seen
                .iter()
                .filter(|(_, record)| record.state != ExcerptState::Queued)
                .min_by_key(|(_, record)| record.at)
                .map(|(key, _)| *key);
            if let Some(evict) = oldest_completed {
                seen.remove(&evict);
            } else {
                return Some(Receipt::Rejected(Rejection::Unavailable));
            }
        }
        let _inserted = seen.insert(
            id,
            Seen {
                session,
                seq: sequence,
                hash,
                at: Instant::now(),
                state: ExcerptState::Queued,
            },
        );
        None
    }

    pub async fn status(&self, id: &str) -> Receipt {
        let Ok(id) = managed::parse_id(id) else {
            return Receipt::Rejected(Rejection::Invalid);
        };
        self.seen
            .lock()
            .await
            .get(&id)
            .map_or(Receipt::Rejected(Rejection::NotFound), |record| {
                Receipt::Accepted(record.state)
            })
    }
}
