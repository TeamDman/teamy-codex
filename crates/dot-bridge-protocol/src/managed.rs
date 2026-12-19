//! The configuration selects an opaque routing ID. A daemon publishes only its
//! process identity. Pairing material never goes into either file.

use crate::DotExcerptBridgeClient;
use crate::RelayState;
use crate::RelayStatus;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::fmt;
use std::fs::File;
use std::fs::{self};
use std::io::ErrorKind;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::process;
use std::time::Duration;
use tokio::time::timeout;
use uuid::Uuid;

pub const PROTOCOL: u32 = 3;
const MAX_ENDPOINT_BYTES: usize = 64 * 1024;

/// Resolve the default per-user Dot bridge state directory.
///
/// # Errors
/// Returns an error when the local configuration directory cannot be resolved.
pub fn root() -> Result<PathBuf> {
    Ok(dirs::config_local_dir()
        .ok_or_else(|| eyre!("local app data unavailable"))?
        .join("teamy-codex")
        .join("dot-bridge"))
}

/// Read the currently selected Dot connection UUID from the default state root.
///
/// # Errors
/// Returns an error if the selection file cannot be read or contains an invalid UUID.
pub fn selection() -> Result<Option<Uuid>> {
    read_selection(&root()?)
}

/// Read the currently selected Dot connection UUID from `directory`.
///
/// # Errors
/// Returns an error if the selection file cannot be read or contains an invalid UUID.
pub fn read_selection(directory: &Path) -> Result<Option<Uuid>> {
    let path = directory.join("connection");
    match fs::read_to_string(&path) {
        Ok(value) => parse_id(value.trim()).map(Some),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => {
            Err(error).wrap_err_with(|| format!("cannot read Dot connection at {}", path.display()))
        }
    }
}

/// Parse a canonical non-nil lowercase hyphenated UUID.
///
/// # Errors
/// Returns an error if `value` is not a canonical non-nil UUID.
pub fn parse_id(value: &str) -> Result<Uuid> {
    let id = Uuid::parse_str(value).wrap_err("expected a Dot connection UUID")?;
    ensure!(
        !id.is_nil() && id.to_string() == value,
        "expected a canonical Dot connection UUID"
    );
    Ok(id)
}

/// Atomically write `data` to `path` via a sibling temporary file and `sync_all`.
///
/// # Errors
/// Returns an error if creating, syncing, or renaming the staged file fails.
pub fn replace(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", Uuid::new_v4()));
    let mut out = File::create_new(&tmp)
        .wrap_err_with(|| format!("could not create staging file {}", tmp.display()))?;
    let written = out.write_all(data).and_then(|()| out.sync_all());
    drop(out);
    if let Err(error) = written.and_then(|()| fs::rename(&tmp, path)) {
        let _cleanup = fs::remove_file(&tmp);
        return Err(error)
            .wrap_err_with(|| format!("could not atomically replace {}", path.display()));
    }
    Ok(())
}

#[derive(Clone, Debug, Eq, PartialEq, Facet)]
pub struct Endpoint {
    pub connection: String,
    pub instance: String,
    pub pid: u32,
    pub protocol: u32,
}

impl Endpoint {
    #[must_use]
    pub fn new(connection: Uuid) -> Self {
        Self {
            connection: connection.to_string(),
            instance: Uuid::new_v4().to_string(),
            pid: process::id(),
            protocol: PROTOCOL,
        }
    }

    /// Derive the local Vox transport address for this endpoint.
    ///
    /// # Errors
    /// Returns an error if `instance` is not a canonical UUID or on unsupported platforms.
    pub fn address(&self) -> Result<String> {
        let instance = parse_id(&self.instance)?;
        #[cfg(windows)]
        return Ok(format!(r"local://\\.\pipe\teamy-dot-{instance}"));
        #[cfg(not(windows))]
        {
            let _ = instance;
            Err(eyre!("managed local pairing requires Windows"))
        }
    }

    /// Return the default `endpoint.json` path for `connection`.
    ///
    /// # Errors
    /// Returns an error when the local app data directory cannot be resolved.
    pub fn file(connection: Uuid) -> Result<PathBuf> {
        Ok(Self::file_in(&root()?, connection))
    }

    #[must_use]
    pub fn file_in(root_dir: &Path, connection: Uuid) -> PathBuf {
        root_dir.join(connection.to_string()).join("endpoint.json")
    }

    /// Publish this endpoint into the default state root.
    ///
    /// # Errors
    /// Returns an error if serialization or atomic replacement fails.
    pub fn publish(&self) -> Result<()> {
        self.publish_in(&root()?)
    }

    /// Publish this endpoint into `root_dir`.
    ///
    /// # Errors
    /// Returns an error if serialization or atomic replacement fails.
    pub fn publish_in(&self, root_dir: &Path) -> Result<()> {
        let connection = parse_id(&self.connection)?;
        let bytes = facet_json::to_vec(self).wrap_err("could not encode Dot relay endpoint")?;
        replace(&Self::file_in(root_dir, connection), &bytes)
    }

    /// Load the published endpoint for `connection` from the default state root.
    ///
    /// # Errors
    /// Returns a `RelayState` describing why the endpoint could not be loaded or validated.
    pub fn load(connection: Uuid) -> Result<Option<Self>, RelayState> {
        let dir = root().map_err(|error| {
            tracing::warn!(%error, "could not resolve Dot bridge root");
            RelayState::Unreachable
        })?;
        Self::load_in(&dir, connection)
    }

    /// Load the published endpoint for `connection` from `root_dir`.
    ///
    /// # Errors
    /// Returns a `RelayState` describing why the endpoint could not be loaded or validated.
    pub fn load_in(root_dir: &Path, connection: Uuid) -> Result<Option<Self>, RelayState> {
        let path = Self::file_in(root_dir, connection);
        let bytes = match fs::read(&path) {
            Ok(bytes) if bytes.len() <= MAX_ENDPOINT_BYTES => bytes,
            Ok(bytes) => {
                tracing::warn!(
                    path = %path.display(),
                    bytes = bytes.len(),
                    "Dot relay endpoint file exceeds size limit"
                );
                return Err(RelayState::Incompatible);
            }
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "could not read Dot relay endpoint");
                return Err(RelayState::Unreachable);
            }
        };
        let endpoint: Self = facet_json::from_slice(&bytes).map_err(|error| {
            tracing::warn!(path = %path.display(), %error, "could not parse Dot relay endpoint");
            RelayState::Incompatible
        })?;
        if endpoint.connection != connection.to_string()
            || endpoint.protocol != PROTOCOL
            || endpoint.pid == 0
            || endpoint.address().is_err()
        {
            tracing::warn!(
                path = %path.display(),
                expected_protocol = PROTOCOL,
                actual_protocol = endpoint.protocol,
                pid = endpoint.pid,
                "Dot relay endpoint metadata is incompatible"
            );
            return Err(RelayState::Incompatible);
        }
        Ok(Some(endpoint))
    }
}

pub struct Paired {
    pub client: DotExcerptBridgeClient,
    pub pairing: String,
    pub endpoint: Endpoint,
    pub status: RelayStatus,
}

impl fmt::Debug for Paired {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Paired")
            .field("endpoint", &self.endpoint)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

#[cfg(windows)]
pub use crate::windows_pairing::protect;

/// Protect an ephemeral pairing secret for the current interactive user.
///
/// # Errors
/// Returns an error on non-Windows platforms.
#[cfg(not(windows))]
pub fn protect(_bytes: &[u8]) -> Result<Vec<u8>> {
    Err(eyre!("managed pairing requires Windows"))
}

/// Probe and verify the local relay for `connection` under the default settings root.
///
/// # Errors
/// Returns a `RelayState` if the relay is stopped, unreachable, incompatible, or rejects pairing.
pub async fn probe(connection: Uuid, executable: &Path) -> Result<Paired, RelayState> {
    let dir = root().map_err(|error| {
        tracing::warn!(%error, "could not resolve Dot bridge root");
        RelayState::Unreachable
    })?;
    probe_in(&dir, connection, executable).await
}

/// Probe and verify the local relay for `connection` under `root_dir`.
///
/// # Errors
/// Returns a `RelayState` if the relay is stopped, unreachable, incompatible, or rejects pairing.
pub async fn probe_in(
    root_dir: &Path,
    connection: Uuid,
    executable: &Path,
) -> Result<Paired, RelayState> {
    let endpoint = Endpoint::load_in(root_dir, connection)?.ok_or(RelayState::Stopped)?;
    timeout(Duration::from_secs(2), pair(endpoint, executable))
        .await
        .map_err(|elapsed| {
            tracing::warn!(%elapsed, "timed out probing Dot relay");
            RelayState::Unreachable
        })?
}

#[cfg(windows)]
async fn pair(endpoint: Endpoint, executable: &Path) -> Result<Paired, RelayState> {
    use crate::windows_pairing::unprotect;
    use crate::windows_pairing::verified_client;

    let client = verified_client(&endpoint, executable).await?;
    let hello = client
        .hello()
        .await
        .map_err(|error| {
            tracing::warn!(%error, "Dot relay hello RPC failed");
            RelayState::Incompatible
        })?
        .ok_or_else(|| {
            tracing::warn!("Dot relay returned empty hello response");
            RelayState::Incompatible
        })?;
    if hello.endpoint != endpoint {
        tracing::warn!(
            expected_pid = endpoint.pid,
            actual_pid = hello.endpoint.pid,
            "Dot relay hello endpoint mismatch"
        );
        return Err(RelayState::Incompatible);
    }
    let pairing = unprotect(&hello.protected_pairing).ok_or_else(|| {
        tracing::warn!("Windows DPAPI could not unprotect Dot relay pairing value");
        RelayState::PairingRejected
    })?;
    let paired = client.paired(pairing.clone()).await.map_err(|error| {
        tracing::warn!(%error, "Dot relay paired RPC failed");
        RelayState::Unreachable
    })?;
    if !paired {
        tracing::warn!("Dot relay rejected ephemeral pairing check");
        return Err(RelayState::PairingRejected);
    }
    let state = if hello.delivery_ready {
        RelayState::DeliveryReady
    } else {
        RelayState::Paired
    };
    let mut status = RelayStatus::new(state, Some(endpoint.pid));
    status.wake = hello.wake;
    Ok(Paired {
        client,
        pairing,
        endpoint,
        status,
    })
}

#[cfg(not(windows))]
async fn pair(_endpoint: Endpoint, _executable: &Path) -> Result<Paired, RelayState> {
    Err(RelayState::Incompatible)
}
