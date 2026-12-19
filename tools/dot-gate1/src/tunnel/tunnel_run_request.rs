#[cfg(test)]
mod tests;

use super::issuer_origin::IssuerOrigin;
use super::tunnel_id::TunnelId;
use super::tunnel_id_source::TunnelIdSource;
use crate::config::Gate1BrokerConfig;
use eyre::Context;
use eyre::ensure;
use std::net::Ipv4Addr;
use std::path::Path;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;
use teamy_broker_sdk::AcquireRequest;
use teamy_broker_sdk::Backend;
use teamy_broker_sdk::Client;
use teamy_broker_sdk::Secret;
use tokio::io::AsyncRead;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::process::Child;
use tokio::process::Command;

const RUNTIME_KEY_ENV: &str = "CONTROL_PLANE_API_KEY";
const DEFAULT_CONTROL_PLANE_ORIGIN: &str = "https://api.openai.com";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_LEASE_CHECK_INTERVAL: Duration = Duration::from_secs(1);
const MIN_LEASE_CHECK_INTERVAL: Duration = Duration::from_millis(25);

pub(crate) struct TunnelRunRequest {
    tunnel_id: TunnelIdSource,
    oauth_issuer: IssuerOrigin,
    tunnel_client: PathBuf,
    tls_ca_bundle: PathBuf,
    destination: String,
    gateway_port: u16,
    health_port: Option<u16>,
    broker_account: String,
    broker_secret_ref: String,
}

impl TunnelRunRequest {
    pub(crate) fn new(
        tunnel_id: Option<String>,
        oauth_issuer: String,
        tunnel_client: PathBuf,
        tls_ca_bundle: PathBuf,
        broker: Gate1BrokerConfig,
        destination: String,
        ports: (u16, Option<u16>),
    ) -> eyre::Result<Self> {
        ensure!(
            ports.0 != 0 && ports.1 != Some(ports.0),
            "invalid loopback ports"
        );
        ensure!(
            tunnel_client.is_absolute()
                && tunnel_client
                    .file_name()
                    .is_some_and(|name| name.eq_ignore_ascii_case("tunnel-client.exe")),
            "select an absolute path to the official tunnel-client.exe"
        );
        ensure!(
            tls_ca_bundle.is_absolute(),
            "select an absolute path to the loopback CA bundle"
        );
        Ok(Self {
            tunnel_id: TunnelIdSource::new(tunnel_id, broker.tunnel_id_ref)?,
            oauth_issuer: oauth_issuer.try_into()?,
            tunnel_client,
            tls_ca_bundle,
            destination,
            gateway_port: ports.0,
            health_port: ports.1,
            broker_account: broker.account,
            broker_secret_ref: broker.runtime_key_ref,
        })
    }

    fn acquire_request(&self) -> AcquireRequest {
        AcquireRequest {
            account: self.broker_account.clone(),
            secret_ref: self.broker_secret_ref.clone(),
            purpose: "Run the inbound-only Dot Gate 1 tunnel".to_owned(),
            requesting_app: "teamy-codex-dot-gate1".to_owned(),
            destination: self.destination.clone(),
            backend: Backend::Memory,
        }
    }

    pub(crate) async fn execute(&self, client: &Client) -> eyre::Result<()> {
        self.validate_launch_files()?;
        let mut interrupt = tokio::signal::windows::ctrl_c()
            .wrap_err("could not register the Gate 1 Ctrl+C handler")?;
        self.run_with(client, |id| self.command(id), async {
            let _ = interrupt.recv().await;
        })
        .await
    }

    fn validate_launch_files(&self) -> eyre::Result<()> {
        ensure!(
            self.tunnel_client.is_file(),
            "tunnel-client.exe was not found"
        );
        ensure!(
            self.tls_ca_bundle.is_file(),
            "loopback CA bundle was not found"
        );
        Ok(())
    }

    fn client_command(executable: &Path) -> Command {
        let mut command = Command::new(executable);
        command.env_clear().creation_flags(CREATE_NO_WINDOW);
        for name in ["SystemRoot", "WINDIR", "TEMP", "TMP"] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        command
    }

    /// Validate the tunnel client executable path and return the explicit OpenAI control-plane
    /// origin passed to both Teamy Broker and `tunnel-client.exe`.
    pub(crate) fn destination(executable: &Path) -> eyre::Result<String> {
        ensure!(
            executable.is_absolute()
                && executable
                    .file_name()
                    .is_some_and(|name| name.eq_ignore_ascii_case("tunnel-client.exe"))
                && executable.is_file(),
            "select an existing absolute path to tunnel-client.exe"
        );
        let origin = IssuerOrigin::try_from(DEFAULT_CONTROL_PLANE_ORIGIN.to_owned())?;
        ensure!(
            !origin.is_loopback() && origin.as_ref().ends_with(".openai.com"),
            "invalid OpenAI control-plane origin"
        );
        Ok(origin.as_ref().to_owned())
    }

    fn command(&self, tunnel_id: &TunnelId) -> Command {
        let localhost = Ipv4Addr::LOCALHOST;
        let gateway = format!("https://{localhost}:{}", self.gateway_port);
        let mut command = Self::client_command(&self.tunnel_client);
        command
            .env("CONTROL_PLANE_TUNNEL_ID", tunnel_id.as_ref())
            .arg("run")
            .arg(format!("--control-plane.base-url={}", self.destination))
            .arg(format!("--control-plane.api-key=env:{RUNTIME_KEY_ENV}"))
            .arg(format!("--mcp.server-url={gateway}/mcp"))
            .arg(format!(
                "--mcp.oauth-trusted-origin={}",
                self.oauth_issuer.as_ref()
            ))
            .arg("--ca-bundle")
            .arg(&self.tls_ca_bundle)
            .arg(format!(
                "--health.listen-addr={localhost}:{}",
                self.health_port.unwrap_or_default()
            ))
            .arg("--log.format=json")
            .arg("--log.level=warn");
        if self.oauth_issuer.is_loopback() {
            // Discovery trust and forwarding to discovered OAuth endpoints are separate.
            command
                .arg(format!("--harpoon.oauth-forward-origin={gateway}"))
                .arg(format!(
                    "--harpoon.oauth-forward-origin={}",
                    self.oauth_issuer.as_ref()
                ));
        }
        command
    }

    async fn run_with(
        &self,
        client: &Client,
        make_command: impl FnOnce(&TunnelId) -> Command,
        cancellation: impl Future<Output = ()>,
    ) -> eyre::Result<()> {
        tokio::pin!(cancellation);
        let Some(tunnel_id) = self
            .tunnel_id
            .resolve(client, &self.broker_account, cancellation.as_mut())
            .await?
        else {
            return Ok(());
        };
        Self::with_lease(
            client,
            self.acquire_request(),
            make_command(&tunnel_id),
            cancellation,
        )
        .await
    }

    pub(crate) async fn wake(
        client: &Client,
        broker: Gate1BrokerConfig,
        executable: PathBuf,
        ca: PathBuf,
        health: PathBuf,
        port: u16,
        cancellation: impl Future<Output = ()>,
    ) -> eyre::Result<()> {
        tokio::pin!(cancellation);
        let destination = Self::destination(&executable)?;
        let source = TunnelIdSource::new(None, broker.tunnel_id_ref)?;
        let Some(id) = source
            .resolve(client, &broker.account, cancellation.as_mut())
            .await?
        else {
            return Ok(());
        };
        let request = AcquireRequest {
            account: broker.account,
            secret_ref: broker.runtime_key_ref,
            purpose: if ca.parent().is_some_and(|dir| dir.join("inline").is_file()) {
                "Run the private Dot voice push tunnel (no incoming tools)"
            } else {
                "Run the read-only synthetic Dot wake tunnel"
            }
            .into(),
            requesting_app: "teamy-codex-dot-gate1".into(),
            destination: destination.clone(),
            backend: Backend::Memory,
        };
        let mut cmd = Self::client_command(&executable);
        let localhost = Ipv4Addr::LOCALHOST;
        cmd.env("CONTROL_PLANE_TUNNEL_ID", id.as_ref())
            .arg("run")
            .arg(format!("--control-plane.base-url={destination}"))
            .arg(format!("--control-plane.api-key=env:{RUNTIME_KEY_ENV}"))
            .arg(format!("--mcp.server-url=https://{localhost}:{port}/mcp"))
            .arg("--ca-bundle")
            .arg(ca)
            .arg(format!("--health.listen-addr={localhost}:0"))
            .arg("--health.url-file")
            .arg(health)
            .arg("--log.level=warn")
            .arg("--log.format=json");
        Self::with_lease(client, request, cmd, cancellation).await
    }

    async fn with_lease(
        client: &Client,
        request: AcquireRequest,
        mut command: Command,
        cancellation: impl Future<Output = ()>,
    ) -> eyre::Result<()> {
        tokio::pin!(cancellation);
        let secret = tokio::select! {
            biased;
            () = &mut cancellation => return Ok(()),
            acquired = client.acquire(request) => acquired?,
        };

        let child_result = Self::run_child(&secret, &mut command, cancellation).await;
        let purge_result = client.purge(Some(secret.lease_id.clone())).await;
        match (child_result, purge_result) {
            (Ok(()), result) => result.wrap_err("could not purge the exact Gate 1 Broker lease"),
            (Err(error), Ok(())) => Err(error),
            (Err(error), Err(purge_error)) => Err(error).wrap_err(format!(
                "Gate 1 also failed to purge its Broker lease: {purge_error:#}"
            )),
        }
    }

    fn next_lease_check_delay(secret: &Secret) -> Duration {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|elapsed| u64::try_from(elapsed.as_millis()).ok())
            .unwrap_or(u64::MAX);
        let remaining_ms = secret.expires_unix_ms().saturating_sub(now_ms);
        Duration::from_millis(remaining_ms)
            .clamp(MIN_LEASE_CHECK_INTERVAL, MAX_LEASE_CHECK_INTERVAL)
    }

    async fn run_child(
        secret: &Secret,
        command: &mut Command,
        cancellation: impl Future<Output = ()>,
    ) -> eyre::Result<()> {
        tokio::pin!(cancellation);
        let mut child = secret.expose(|bytes| {
            let token = std::str::from_utf8(bytes)
                .map_err(|_| eyre::eyre!("invalid tunnel key encoding"))?;
            ensure!(
                !token.is_empty() && token.bytes().all(|byte| byte.is_ascii_graphic()),
                "invalid tunnel key format"
            );
            let launched = command
                .env(RUNTIME_KEY_ENV, token)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .spawn();
            command.env_remove(RUNTIME_KEY_ENV);
            launched.wrap_err("could not start the Gate 1 tunnel client")
        })??;

        // Drain stderr/stdout without logging upstream text or credential-bearing values.
        let stderr = child
            .stderr
            .take()
            .map(|stream| tokio::spawn(drain_diagnostics(stream)));
        let stdout = child
            .stdout
            .take()
            .map(|stream| tokio::spawn(drain_diagnostics(stream)));
        let result = loop {
            if let Err(error) = secret.expose(|_| ()) {
                break Err(error);
            }
            let delay = Self::next_lease_check_delay(secret);
            tokio::select! {
                biased;
                () = &mut cancellation => break Ok(()),
                () = tokio::time::sleep(delay) => {}
                status = child.wait() => {
                    break status.wrap_err("could not wait for the tunnel client").and_then(|status| {
                        secret.expose(|_| ())?;
                        ensure!(status.success(), "the tunnel client exited with {status}");
                        Ok(())
                    });
                }
            }
        };
        let stopped = Self::terminate_and_reap(&mut child).await;
        for task in [stderr, stdout].into_iter().flatten() {
            let _ = task.await;
        }
        stopped.and(result)
    }

    async fn terminate_and_reap(child: &mut Child) -> eyre::Result<()> {
        if child.try_wait()?.is_none()
            && let Err(error) = child.start_kill()
            && child.try_wait()?.is_none()
        {
            return Err(error).wrap_err("could not terminate the Gate 1 tunnel client");
        }
        tokio::time::timeout(Duration::from_secs(5), child.wait())
            .await
            .wrap_err("timed out reaping the Gate 1 tunnel client")?
            .wrap_err("could not reap the Gate 1 tunnel client")?;
        Ok(())
    }
}

fn classify_tunnel_diagnostic(log: &str) -> Option<&'static str> {
    for (words, diagnosis) in [
        (
            &[
                "status_code=401",
                "status_code\":401",
                "status 401",
                "status=401",
                "unauthorized",
                "invalid api key",
                "invalid_api_key",
            ][..],
            "OpenAI rejected authentication (401)",
        ),
        (
            &[
                "status_code=403",
                "status_code\":403",
                "status 403",
                "status=403",
                "forbidden",
                "permission denied",
            ][..],
            "tunnel or organization permission was denied (403)",
        ),
        (
            &["status 404", "status=404", "not found"][..],
            "a required endpoint or tunnel was not found",
        ),
        (
            &[
                "x509:",
                "certificate signed",
                "certificate verify",
                "unknown authority",
            ][..],
            "TLS certificate validation failed",
        ),
        (
            &["address already in use", "only one usage of each socket"][..],
            "local address is already in use",
        ),
        (
            &["connection refused", "actively refused"][..],
            "a required connection was refused",
        ),
        (
            &["no such host", "dns lookup", "getaddrinfo"][..],
            "host lookup failed",
        ),
        (
            &[
                "lease conflict",
                "already active",
                "another client",
                "duplicate client",
            ][..],
            "the tunnel already has an active client",
        ),
        (
            &["unknown flag", "invalid argument", "requires a value"][..],
            "the tunnel client rejected its arguments",
        ),
    ] {
        if words.iter().any(|word| log.contains(word)) {
            return Some(diagnosis);
        }
    }
    None
}

async fn drain_diagnostics(mut stream: impl AsyncRead + Unpin) {
    let mut bytes = [0_u8; 1024];
    let mut tail = String::new();
    let mut last = None;
    while let Ok(count) = stream.read(&mut bytes).await {
        if count == 0 {
            break;
        }
        tail.push_str(&String::from_utf8_lossy(&bytes[..count]).to_ascii_lowercase());
        if let Some(kind) = classify_tunnel_diagnostic(&tail) {
            if Some(kind) != last {
                let mut stderr = tokio::io::stderr();
                let _written = stderr
                    .write_all(format!("Tunnel diagnostic: {kind}\n").as_bytes())
                    .await;
            }
            last = Some(kind);
        }
        tail = tail
            .chars()
            .rev()
            .take(200)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
    }
}
