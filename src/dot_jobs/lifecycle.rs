//! One owner lock per routing ID. A separate startup lock serializes launchers
//! without relying on a PID file for ownership or killing a slow process.

use super::DotJobServer;
use super::excerpt_bridge;
use super::wake;
use super::wake_settings::WakeSettings;
use crate::dot_gate1_config::Gate1BrokerConfigPath;
use eyre::Context;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::env;
use std::fs::File;
use std::fs::TryLockError;
use std::fs::{self};
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use teamy_cancellation::CancellationScope;
use teamy_dot_bridge_protocol::RelayState;
use teamy_dot_bridge_protocol::RelayStatus;
use teamy_dot_bridge_protocol::launch::Action;
use teamy_dot_bridge_protocol::managed::Endpoint;
use teamy_dot_bridge_protocol::managed::{self};
use tokio::sync::Notify;
use tokio::time::Instant;
use tokio::time::sleep;
use tokio::time::timeout;
use uuid::Uuid;

#[derive(Facet, Debug)]
pub(crate) struct Settings {
    connection_configured: bool,
    wake_configured: bool,
    inline_push: bool,
    protocol: u32,
}

pub(crate) fn settings(directory: &Path) -> Result<Settings> {
    let selected = managed::read_selection(directory)?;
    let connection_dir = selected.map(|id| directory.join(id.to_string()));
    Ok(Settings {
        connection_configured: selected.is_some(),
        inline_push: connection_dir
            .as_ref()
            .is_some_and(|dir| dir.join("inline").is_file()),
        wake_configured: connection_dir
            .as_ref()
            .is_some_and(|dir| dir.join("wake.json").is_file()),
        protocol: managed::PROTOCOL,
    })
}

/// Verify configured files offline. Never ask Broker to resolve a secret here.
pub(crate) fn check_wake(directory: &Path, id: Uuid, installed: bool) -> Result<()> {
    let dir = directory.join(id.to_string());
    if !dir.join("wake.json").try_exists()? {
        return Ok(());
    }
    WakeSettings::load(&dir)?;
    if installed {
        let config = Gate1BrokerConfigPath::resolve(None)?.status()?;
        ensure!(
            config.account_configured
                && config.runtime_key_ref_configured
                && config.tunnel_id_ref_configured,
            "configure both Broker references with dot-gate1 config set"
        );
        wake::runner()?;
    }
    Ok(())
}

pub(crate) fn configure(
    directory: &Path,
    selection: Option<&str>,
    clear: bool,
    client: Option<PathBuf>,
    disable_wake: bool,
    inline_push: bool,
) -> Result<Settings> {
    fs::create_dir_all(directory)?;
    let _lock = try_lock(directory, "settings.lock")?
        .ok_or_else(|| eyre!("another Dot configuration change is in progress"))?;
    let path = directory.join("connection");
    ensure!(
        !(client.is_some() && disable_wake),
        "choose --wake-client or --disable-wake"
    );
    ensure!(
        !inline_push || client.is_some(),
        "specify --wake-client with --inline-push"
    );
    if clear {
        if let Ok(Some(id)) = managed::read_selection(directory) {
            let dir = directory.join(id.to_string());
            if dir.exists() {
                let _owner = try_lock(&dir, "owner.lock")?
                    .ok_or_else(|| eyre!("stop this connection before clearing it"))?;
                remove_wake(directory, id)?;
            }
        }
        match fs::remove_file(&path) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
    } else {
        let id = match selection {
            Some(value) => managed::parse_id(value)?,
            None => managed::read_selection(directory)?.unwrap_or_else(Uuid::new_v4),
        };
        if disable_wake {
            let dir = directory.join(id.to_string());
            if dir.exists() {
                let _owner = try_lock(&dir, "owner.lock")?
                    .ok_or_else(|| eyre!("stop this connection before disabling its tunnel"))?;
                remove_wake(directory, id)?;
            }
        }
        if let Some(client_path) = client {
            let config = WakeSettings::new(client_path)?;
            let dir = directory.join(id.to_string());
            fs::create_dir_all(&dir)?;
            let _owner = try_lock(&dir, "owner.lock")?
                .ok_or_else(|| eyre!("stop this connection before changing its tunnel"))?;
            remove_wake(directory, id)?;
            if inline_push {
                managed::replace(&dir.join("inline"), b"push-v1")?;
            }
            managed::replace(&dir.join("wake.json"), &facet_json::to_vec(&config)?)?;
        }
        managed::replace(&path, id.to_string().as_bytes())?;
    }
    settings(directory)
}

fn remove_wake(directory: &Path, id: Uuid) -> Result<()> {
    let dir = directory.join(id.to_string());
    for name in ["inline", "recipient", "wake.json"] {
        if let Err(error) = fs::remove_file(dir.join(name))
            && error.kind() != ErrorKind::NotFound
        {
            return Err(error.into());
        }
    }
    Ok(())
}

const WAIT: Duration = Duration::from_secs(15);
const RETRY: Duration = Duration::from_millis(100);

pub(super) struct Control {
    pub endpoint: Endpoint,
    pub protected_pairing: Vec<u8>,
    pub stop: Notify,
    pub wake: wake::Wake,
}

fn connection_dir(root_dir: &Path, id: Uuid) -> Result<PathBuf> {
    let dir = root_dir.join(id.to_string());
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn try_lock(dir: &Path, name: &str) -> Result<Option<File>> {
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(name))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error.into()),
    }
}

async fn serialize(dir: &Path, name: &str) -> Result<File> {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(lock) = try_lock(dir, name)? {
            return Ok(lock);
        }
        ensure!(
            Instant::now() < deadline,
            "Dot operation still in progress, retry shortly"
        );
        sleep(RETRY).await;
    }
}

pub(crate) fn root_dir(config_dir: Option<PathBuf>) -> Result<PathBuf> {
    config_dir.map_or_else(managed::root, Ok)
}

pub(crate) fn connection_in(root_dir: &Path, value: Option<&str>) -> Result<Uuid> {
    if let Some(id) = value {
        return managed::parse_id(id);
    }
    managed::read_selection(root_dir)?
        .ok_or_else(|| eyre!("select a connection with dot-jobs config set"))
}

pub(crate) async fn run_in(
    root_dir: &Path,
    id: Uuid,
    cancellation: CancellationScope,
) -> Result<()> {
    let dir = connection_dir(root_dir, id)?;
    let _owner =
        try_lock(&dir, "owner.lock")?.ok_or_else(|| eyre!("connection already has an owner"))?;
    let endpoint = Endpoint::new(id);
    let address = endpoint.address()?;
    let key = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let control = Arc::new(Control {
        endpoint: endpoint.clone(),
        protected_pairing: managed::protect(key.as_bytes())?,
        stop: Notify::new(),
        wake: wake::Wake::configured(root_dir.to_owned(), &dir),
    });
    let server = DotJobServer::local_only(&key, Arc::clone(&control));
    drop(key);
    endpoint.publish_in(root_dir)?;
    let result = tokio::select! {
        result = excerpt_bridge::serve(address, server) => result,
        () = cancellation.cancelled() => Ok(()),
        () = control.stop.notified() => {
            // Give the authenticated shutdown response a chance to flush.
            sleep(RETRY).await;
            Ok(())
        }
    };
    control.wake.stop().await;
    let endpoint_file = Endpoint::file_in(root_dir, id);
    if let Err(error) = fs::remove_file(&endpoint_file)
        && error.kind() != ErrorKind::NotFound
    {
        tracing::warn!(path = %endpoint_file.display(), %error, "could not remove Dot relay endpoint file");
    }
    result
}

pub(crate) async fn ensure_running_in(
    root_dir: &Path,
    explicit_root: bool,
    id: Uuid,
) -> Result<RelayStatus> {
    ensure!(cfg!(windows), "managed pairing requires Windows");
    let dir = connection_dir(root_dir, id)?;
    let _startup = serialize(&dir, "startup.lock").await?;
    let exe = env::current_exe()?;
    let mut child = None;
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(owner) = try_lock(&dir, "owner.lock")? {
            // An unlocked owner means any previously published endpoint is stale.
            if child.is_none() {
                match fs::remove_file(Endpoint::file_in(root_dir, id)) {
                    Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
                    _ => {}
                }
                drop(owner);
                child = Some(Action::Daemon.spawn_in(id, explicit_root.then_some(root_dir))?);
            }
        } else {
            match managed::probe_in(root_dir, id, &exe).await {
                Ok(paired) => {
                    let mut status = paired.status;
                    status.wake = timeout(
                        Duration::from_secs(4),
                        paired.client.ensure_wake(paired.pairing),
                    )
                    .await
                    .wrap_err("timed out requesting wake status from Dot relay")?
                    .map_err(|error| eyre!("could not start wake service: {error:?}"))?;
                    return Ok(status);
                }
                Err(RelayState::Incompatible | RelayState::PairingRejected) => {
                    bail!("the running Dot relay has an incompatible identity or pairing");
                }
                Err(state) => {
                    tracing::debug!(?state, "waiting for Dot relay to become ready");
                }
            }
        }
        if let Some(process) = child.as_mut() {
            ensure!(
                process.try_wait()?.is_none(),
                "Dot relay exited before becoming ready"
            );
        }
        ensure!(
            Instant::now() < deadline,
            "Dot relay has not become ready, retry shortly"
        );
        sleep(RETRY).await;
    }
}

pub(crate) async fn status_in(root_dir: &Path, id: Uuid) -> Result<RelayStatus> {
    let dir = root_dir.join(id.to_string());
    if !dir.join("owner.lock").exists() || try_lock(&dir, "owner.lock")?.is_some() {
        return Ok(RelayStatus::new(RelayState::Stopped, None));
    }
    Ok(
        match managed::probe_in(root_dir, id, &env::current_exe()?).await {
            Ok(paired) => paired.status,
            Err(RelayState::Stopped) => RelayStatus::new(RelayState::Starting, None),
            Err(state) => RelayStatus::new(state, None),
        },
    )
}

pub(crate) async fn stop_in(root_dir: &Path, id: Uuid) -> Result<RelayStatus> {
    let dir = connection_dir(root_dir, id)?;
    let _startup = serialize(&dir, "startup.lock").await?;
    if try_lock(&dir, "owner.lock")?.is_none() {
        let paired = managed::probe_in(root_dir, id, &env::current_exe()?)
            .await
            .map_err(|state| eyre!("cannot verify owner ({state:?}), leaving process untouched"))?;
        match timeout(
            Duration::from_secs(2),
            paired.client.shutdown(paired.pairing),
        )
        .await
        {
            Ok(Ok(true)) => {}
            Ok(Ok(false)) => {
                tracing::warn!("Dot relay rejected authenticated shutdown request");
            }
            Ok(Err(error)) => {
                tracing::warn!(?error, "Dot relay shutdown RPC returned error");
            }
            Err(elapsed) => {
                tracing::warn!(%elapsed, "timed out waiting for Dot relay shutdown reply");
            }
        }
        let _owner = serialize(&dir, "owner.lock").await?;
    }
    Ok(RelayStatus::new(RelayState::Stopped, None))
}
