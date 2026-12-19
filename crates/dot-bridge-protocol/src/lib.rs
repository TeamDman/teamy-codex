//! Local Vox contract and per-user discovery. No UI or hosted credentials.

pub mod launch;
pub mod managed;
#[cfg(windows)]
mod windows_pairing;

use facet::Facet;
use std::fmt;

pub const MAX_EXCERPT_BYTES: usize = 2048;
/// Legacy cap for the separate manually-provisioned `read_excerpt` fetch path.
/// Private voice push accepts any positive `u32` sequence number.
pub const MAX_SESSION_BATCHES: u32 = 10;

/// Stable UUID strings are used for cross-session idempotency.
#[derive(Clone, Eq, PartialEq, Facet)]
pub struct SubmitExcerpt {
    pub batch_id: String,
    pub session_id: String,
    pub sequence: u32,
    pub text: String,
}

impl fmt::Debug for SubmitExcerpt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SubmitExcerpt")
            .field("batch_id", &self.batch_id)
            .field("session_id", &self.session_id)
            .field("sequence", &self.sequence)
            .field("text_bytes", &self.text.len())
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum ExcerptState {
    /// Accepted by the local daemon, not proof of transmission.
    Queued,
    /// The event delivery endpoint accepted the notification.
    Delivered,
    /// The hosted reader fetched the excerpt. Not proof of a visible Dot reply.
    Fetched,
    /// The notification could not be delivered.
    DeliveryFailed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum Rejection {
    Unpaired,
    Invalid,
    Conflict,
    Unavailable,
    NotFound,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum Receipt {
    Accepted(ExcerptState),
    Rejected(Rejection),
}

/// Independent from excerpt authorization. Even Ready permits only synthetic IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[repr(u8)]
pub enum WakeState {
    Disabled,
    Starting,
    WaitingForSubscription,
    Ready,
    AwaitingApproval,
    PushReady,
    Unavailable,
}

/// The only data returned to callers of the public lifecycle commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[repr(u8)]
pub enum RelayState {
    NotConfigured,
    Stopped,
    Starting,
    PairingRejected,
    Incompatible,
    Unreachable,
    Paired,
    DeliveryReady,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
pub struct RelayStatus {
    pub state: RelayState,
    pub process_id: Option<u32>,
    pub protocol: u32,
    pub wake: WakeState,
}

impl RelayStatus {
    #[must_use]
    pub const fn new(state: RelayState, process_id: Option<u32>) -> Self {
        Self {
            state,
            process_id,
            protocol: managed::PROTOCOL,
            wake: WakeState::Disabled,
        }
    }
}

/// Windows protects the ephemeral local pairing for the interactive user.
/// This reply is only ever exchanged in memory, on the local Vox lane.
#[derive(Clone, PartialEq, Eq, Facet)]
pub struct RelayHello {
    pub endpoint: managed::Endpoint,
    pub protected_pairing: Vec<u8>,
    pub delivery_ready: bool,
    pub wake: WakeState,
}

impl fmt::Debug for RelayHello {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RelayHello")
            .field("endpoint", &self.endpoint)
            .field("protected_pairing_bytes", &self.protected_pairing.len())
            .field("delivery_ready", &self.delivery_ready)
            .field("wake", &self.wake)
            .finish()
    }
}

#[vox::service]
pub trait DotExcerptBridge {
    /// Absent for manually provisioned, unmanaged listeners.
    async fn hello(&self) -> Option<RelayHello>;
    async fn shutdown(&self, pairing: String) -> bool;
    /// Only the local paired launcher may ask for a tunnel. Sends no event.
    async fn ensure_wake(&self, pairing: String) -> WakeState;
    /// Fresh server-generated UUID only. Takes no text or externally supplied ID.
    async fn test_wake(&self, pairing: String) -> Option<String>;
    async fn approve_push(&self, pairing: String, marker: String) -> bool;
    /// Authenticate the local pairing before accepting a payload.
    async fn paired(&self, pairing: String) -> bool;
    async fn submit_excerpt(&self, pairing: String, excerpt: SubmitExcerpt) -> Receipt;
    async fn get_excerpt_status(&self, pairing: String, batch_id: String) -> Receipt;
}

pub use vox;

/// Reject remote transports before the local pairing value can be sent.
#[must_use]
pub fn valid_local_address(value: &str) -> bool {
    let Some(address) = value.strip_prefix("local://") else {
        return false;
    };
    if address.len() > 256 || address.chars().any(char::is_control) {
        return false;
    }
    #[cfg(windows)]
    {
        address
            .strip_prefix(r"\\.\pipe\teamy-dot-")
            .is_some_and(|suffix| {
                suffix.len() >= 20
                    && suffix
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
    }
    #[cfg(not(windows))]
    {
        address.starts_with('/') && address.ends_with(".sock")
    }
}
