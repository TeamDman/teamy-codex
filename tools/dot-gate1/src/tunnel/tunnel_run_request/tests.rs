use super::TunnelRunRequest;
use crate::config::Gate1BrokerConfig;
use sha2::Digest;
use sha2::Sha256;
use std::env;
use std::fs;
use std::future::pending;
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use teamy_broker_sdk::AcquireRequest;
use teamy_broker_sdk::Backend;
use teamy_broker_sdk::Client;
use teamy_broker_sdk::FailureKind;
use teamy_broker_sdk::protocol::CAPABILITIES;
use teamy_broker_sdk::protocol::Hello;
use teamy_broker_sdk::protocol::Request;
use teamy_broker_sdk::protocol::Response;
use teamy_broker_sdk::protocol::VERSION;
use teamy_broker_sdk::protocol::wire;
use tokio::net::windows::named_pipe::NamedPipeServer;
use tokio::net::windows::named_pipe::ServerOptions;
use tokio::process::Command;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::timeout;
use uuid::Uuid;
fn account() -> &'static str {
    static VALUE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    VALUE.get_or_init(|| format!("{}@example.test", Uuid::new_v4()))
}
fn tunnel_id() -> &'static str {
    static VALUE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    VALUE.get_or_init(|| format!("tunnel_{}", Uuid::new_v4().simple()))
}
fn referenced_tunnel_id() -> &'static str {
    static VALUE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    VALUE.get_or_init(|| format!("tunnel_{}", Uuid::new_v4().simple()))
}
fn runtime_key_ref() -> &'static str {
    static VALUE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    VALUE.get_or_init(|| {
        format!(
            "op://{}/{}/{}",
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4()
        )
    })
}
fn tunnel_id_ref() -> &'static str {
    static VALUE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    VALUE.get_or_init(|| {
        format!(
            "op://{}/{}/{}",
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4()
        )
    })
}
fn synthetic_key() -> &'static str {
    static VALUE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    VALUE.get_or_init(|| Uuid::new_v4().simple().to_string())
}
fn destination() -> &'static str {
    static VALUE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    VALUE.get_or_init(|| format!("https://{}.test", Uuid::new_v4()))
}
fn loopback_port() -> eyre::Result<u16> {
    Ok(
        std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?
            .local_addr()?
            .port(),
    )
}
const MARKER_ENV: &str = "TEAMY_DOT_GATE1_TEST_MARKER";
const HOLD_ENV: &str = "TEAMY_DOT_GATE1_TEST_HOLD_MARKER";
const TEST_DEADLINE: Duration = Duration::from_secs(12);

fn run_request(
    tunnel_id: Option<&str>,
    tunnel_id_ref: Option<&str>,
) -> eyre::Result<TunnelRunRequest> {
    let executable = env::current_exe()?.with_file_name("tunnel-client.exe");
    let ca_bundle = executable.with_file_name("synthetic-oauth-ca.pem");
    TunnelRunRequest::new(
        tunnel_id.map(str::to_owned),
        format!("https://{}.test", Uuid::new_v4()),
        executable,
        ca_bundle,
        Gate1BrokerConfig {
            account: account().into(),
            runtime_key_ref: runtime_key_ref().into(),
            tunnel_id_ref: tunnel_id_ref.map(str::to_owned),
        },
        destination().into(),
        (loopback_port()?, None),
    )
}

fn expected_runtime_key_acquisition(_tunnel_id: &str) -> AcquireRequest {
    AcquireRequest {
        account: account().into(),
        secret_ref: runtime_key_ref().into(),
        purpose: "Run the inbound-only Dot Gate 1 tunnel".into(),
        requesting_app: "teamy-codex-dot-gate1".into(),
        destination: destination().into(),
        backend: Backend::Memory,
    }
}

fn expected_tunnel_id_acquisition() -> AcquireRequest {
    AcquireRequest {
        account: account().into(),
        secret_ref: tunnel_id_ref().into(),
        purpose: "Resolve the Dot Gate 1 tunnel ID".into(),
        requesting_app: "teamy-codex-dot-gate1".into(),
        destination: "local tunnel selection".into(),
        backend: Backend::Memory,
    }
}

async fn read_request(pipe: &mut NamedPipeServer) -> eyre::Result<Request> {
    pipe.connect().await?;
    wire::write(
        pipe,
        &Hello {
            version: VERSION,
            capabilities: CAPABILITIES.iter().map(ToString::to_string).collect(),
            instance_id: Uuid::new_v4().to_string(),
        },
    )
    .await?;
    let hello: Hello = wire::read(pipe).await?;
    assert!(hello.compatible());
    wire::read(pipe).await
}

fn broker_endpoint() -> eyre::Result<(Client, String, NamedPipeServer)> {
    let endpoint = format!(r"\\.\pipe\teamy-dot-gate1-fixture-{}", Uuid::new_v4());
    let acquisition = ServerOptions::new()
        .first_pipe_instance(true)
        .reject_remote_clients(true)
        .create(&endpoint)?;
    let client = Client::new(None)?
        .with_endpoint(endpoint.clone())
        .with_deadlines(Duration::from_secs(2), Duration::from_secs(5));
    Ok((client, endpoint, acquisition))
}

async fn expect_acquisition(
    pipe: &mut NamedPipeServer,
    expected: AcquireRequest,
) -> eyre::Result<()> {
    let request = read_request(pipe).await?;
    assert_eq!(request.operation, "acquire");
    assert_eq!(request.acquire, Some(expected));
    assert_eq!(request.lease_id, None);
    Ok(())
}

async fn grant_lease(
    pipe: &mut NamedPipeServer,
    value: &str,
    lease_millis: u64,
) -> eyre::Result<String> {
    let lease_id = Uuid::new_v4().to_string();
    wire::write(
        pipe,
        &Response {
            code: "granted".into(),
            lease_id: Some(lease_id.clone()),
            expires_unix_ms: Some(wire::unix_ms()? + lease_millis),
            remaining_millis: Some(lease_millis),
            ..Response::default()
        },
    )
    .await?;
    wire::write_secret(pipe, value.as_bytes()).await?;
    Ok(lease_id)
}

async fn expect_purge(pipe: &mut NamedPipeServer, lease_id: String) -> eyre::Result<()> {
    let request = read_request(pipe).await?;
    assert_eq!(request.operation, "purge");
    assert_eq!(request.lease_id, Some(lease_id));
    assert_eq!(request.acquire, None);
    wire::write(pipe, &Response::code("ok")).await
}

async fn serve_runtime_key(
    endpoint: String,
    mut acquisition: NamedPipeServer,
    tunnel_id: &str,
    lease_millis: Option<u64>,
) -> eyre::Result<()> {
    expect_acquisition(
        &mut acquisition,
        expected_runtime_key_acquisition(tunnel_id),
    )
    .await?;
    let Some(lease_millis) = lease_millis else {
        return wire::write(
            &mut acquisition,
            &Response::failure(FailureKind::UserDenied),
        )
        .await;
    };
    let mut cleanup = ServerOptions::new()
        .reject_remote_clients(true)
        .create(&endpoint)?;
    let lease_id = grant_lease(&mut acquisition, synthetic_key(), lease_millis).await?;
    expect_purge(&mut cleanup, lease_id).await
}

fn broker_fixture(
    lease_millis: Option<u64>,
) -> eyre::Result<(Client, JoinHandle<eyre::Result<()>>)> {
    let (client, endpoint, acquisition) = broker_endpoint()?;
    let server = tokio::spawn(serve_runtime_key(
        endpoint,
        acquisition,
        tunnel_id(),
        lease_millis,
    ));
    Ok((client, server))
}

fn referenced_tunnel_broker_fixture(
    stored_tunnel_id: &'static str,
    rejection_finished: Option<oneshot::Receiver<()>>,
) -> eyre::Result<(Client, JoinHandle<eyre::Result<()>>)> {
    let (client, endpoint, mut identity_acquisition) = broker_endpoint()?;
    let server = tokio::spawn(async move {
        expect_acquisition(&mut identity_acquisition, expected_tunnel_id_acquisition()).await?;
        let mut identity_cleanup = ServerOptions::new()
            .reject_remote_clients(true)
            .create(&endpoint)?;
        let identity_lease =
            grant_lease(&mut identity_acquisition, stored_tunnel_id, 8_000).await?;
        let key_acquisition = ServerOptions::new()
            .reject_remote_clients(true)
            .create(&endpoint)?;
        expect_purge(&mut identity_cleanup, identity_lease).await?;
        if let Some(finished) = rejection_finished {
            tokio::select! {
                biased;
                connection = key_acquisition.connect() => {
                    connection?;
                    eyre::bail!("rejected tunnel ID unexpectedly reached another Broker request");
                }
                rejection = finished => {
                    rejection?;
                    Ok(())
                }
            }
        } else {
            serve_runtime_key(endpoint, key_acquisition, stored_tunnel_id, Some(8_000)).await
        }
    });
    Ok((client, server))
}

struct ProbeMarker(PathBuf);

impl ProbeMarker {
    fn new() -> Self {
        Self(env::temp_dir().join(format!("teamy-dot-gate1-test-{}.marker", Uuid::new_v4())))
    }

    fn command(&self, hold_marker: bool) -> eyre::Result<Command> {
        let (_, module) = module_path!().split_once("::").expect("crate module path");
        let child_test = format!("{module}::child_probe");
        let mut command = Command::new(env::current_exe()?);
        command
            .args(["--exact", &child_test, "--ignored"])
            .env(MARKER_ENV, &self.0)
            .env(HOLD_ENV, if hold_marker { "yes" } else { "no" })
            .env(
                "TEST_KEY_DIGEST",
                format!("{:x}", Sha256::digest(synthetic_key())),
            )
            .env_remove("CONTROL_PLANE_API_KEY")
            .kill_on_drop(true);
        Ok(command)
    }

    fn assert_child_ran_and_closed_file(&self) -> eyre::Result<()> {
        assert_eq!(
            fs::read_to_string(&self.0)?,
            "synthetic runtime key received"
        );
        Ok(())
    }
}

impl Drop for ProbeMarker {
    fn drop(&mut self) {
        let _cleanup = fs::remove_file(&self.0);
    }
}

#[test]
fn oauth_forwarding_is_limited_to_the_exact_local_origins() -> eyre::Result<()> {
    use super::TunnelId;

    let mut request = run_request(Some(tunnel_id()), None)?;
    let tunnel_id = TunnelId::try_from(tunnel_id().to_owned())?;
    let public = request.command(&tunnel_id);
    assert!(public.as_std().get_args().all(|arg| {
        !arg.to_string_lossy()
            .starts_with("--harpoon.oauth-forward-origin")
    }));

    let host = std::net::Ipv4Addr::LOCALHOST;
    let issuer = format!("https://{host}:{}", loopback_port()?);
    request.oauth_issuer = issuer.clone().try_into()?;
    let local = request.command(&tunnel_id);
    let flags = local
        .as_std()
        .get_args()
        .map(|s| s.to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    assert!(flags.contains(&format!("--mcp.oauth-trusted-origin={issuer}")));
    assert!(!flags.iter().any(|s| s.contains(tunnel_id.as_ref())));
    let origins = flags
        .iter()
        .filter_map(|s| s.strip_prefix("--harpoon.oauth-forward-origin="))
        .collect::<Vec<_>>();
    assert_eq!(
        origins,
        [format!("https://{host}:{}", request.gateway_port), issuer]
    );
    Ok(())
}

#[test]
fn disallows_other_private_addresses_and_issuer_urls_with_paths() {
    use super::IssuerOrigin;

    let port = loopback_port().unwrap();
    let host = std::net::Ipv4Addr::LOCALHOST;
    let other = std::net::Ipv4Addr::new(127, 0, 0, 2);
    let private = std::net::Ipv4Addr::new(192, 168, 1, 2);
    for invalid in [
        format!("http://{host}:{port}"),
        format!("https://{other}:{port}"),
        format!("https://{private}:{port}"),
        format!("https://{host}:0"),
        format!("https://{host}:{port}/authorize"),
        format!("https://user@{host}:{port}"),
    ] {
        assert!(IssuerOrigin::try_from(invalid).is_err());
    }
}

#[test]
#[ignore = "Invoked by the tunnel tests as a synthetic child process"]
fn child_probe() -> eyre::Result<()> {
    let Some(path) = env::var_os(MARKER_ENV) else {
        return Ok(());
    };
    assert!(
        env::var("CONTROL_PLANE_API_KEY")
            .is_ok_and(|value| Some(format!("{:x}", Sha256::digest(value)))
                == env::var("TEST_KEY_DIGEST").ok()),
        "child did not receive the expected synthetic runtime key"
    );
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(path)?;
    file.write_all(b"synthetic runtime key received")?;
    if env::var(HOLD_ENV).as_deref() == Ok("yes") {
        thread::sleep(TEST_DEADLINE);
    }
    drop(file);
    Ok(())
}

#[tokio::test]
async fn broker_denial_preserves_failure_and_prevents_child_launch() -> eyre::Result<()> {
    let request = run_request(Some(tunnel_id()), None)?;
    let unavailable =
        env::current_exe()?.with_file_name(format!("synthetic-missing-{}.exe", Uuid::new_v4()));
    let (client, broker) = broker_fixture(None)?;
    let error = timeout(
        TEST_DEADLINE,
        request.run_with(&client, |_| Command::new(unavailable), pending()),
    )
    .await?
    .expect_err("broker denial must terminate the run");
    assert_eq!(
        error.downcast_ref::<FailureKind>(),
        Some(&FailureKind::UserDenied)
    );
    timeout(TEST_DEADLINE, broker).await???;
    Ok(())
}

#[tokio::test]
async fn granted_key_is_passed_to_child_and_exact_lease_is_purged() -> eyre::Result<()> {
    let request = run_request(Some(tunnel_id()), None)?;
    let marker = ProbeMarker::new();
    let command = marker.command(false)?;
    let (client, broker) = broker_fixture(Some(8_000))?;
    timeout(
        TEST_DEADLINE,
        request.run_with(&client, |_| command, pending()),
    )
    .await??;
    marker.assert_child_ran_and_closed_file()?;
    timeout(TEST_DEADLINE, broker).await???;
    Ok(())
}

#[tokio::test]
async fn lease_expiry_stops_child_and_purges_exact_lease() -> eyre::Result<()> {
    let request = run_request(Some(tunnel_id()), None)?;
    let marker = ProbeMarker::new();
    let command = marker.command(true)?;
    let (client, broker) = broker_fixture(Some(2_500))?;
    let error = timeout(
        TEST_DEADLINE,
        request.run_with(&client, |_| command, pending()),
    )
    .await?
    .expect_err("lease expiry must terminate the run");
    assert!(error.to_string().contains("lease expired"));
    marker.assert_child_ran_and_closed_file()?;
    timeout(TEST_DEADLINE, broker).await???;
    Ok(())
}

#[tokio::test]
async fn referenced_tunnel_id_is_purged_before_runtime_key_acquisition() -> eyre::Result<()> {
    let request = run_request(None, Some(tunnel_id_ref()))?;
    let marker = ProbeMarker::new();
    let command = marker.command(false)?;
    let (client, broker) = referenced_tunnel_broker_fixture(referenced_tunnel_id(), None)?;
    timeout(
        TEST_DEADLINE,
        request.run_with(
            &client,
            |resolved| {
                assert_eq!(resolved.as_ref(), referenced_tunnel_id());
                command
            },
            pending(),
        ),
    )
    .await??;
    marker.assert_child_ran_and_closed_file()?;
    timeout(TEST_DEADLINE, broker).await???;
    Ok(())
}

async fn reject_referenced_tunnel_id(
    explicit_tunnel_id: Option<&str>,
    stored_tunnel_id: &'static str,
) -> eyre::Result<()> {
    let request = run_request(explicit_tunnel_id, Some(tunnel_id_ref()))?;
    let (finished, rejection_finished) = oneshot::channel();
    let (client, broker) =
        referenced_tunnel_broker_fixture(stored_tunnel_id, Some(rejection_finished))?;
    let outcome = timeout(
        TEST_DEADLINE,
        request.run_with(
            &client,
            |_| panic!("a rejected tunnel ID must not construct the child command"),
            pending(),
        ),
    )
    .await?;
    let _ = finished.send(());
    timeout(TEST_DEADLINE, broker).await???;
    assert!(
        outcome.is_err(),
        "the runner must reject the configured tunnel ID"
    );
    Ok(())
}

#[tokio::test]
async fn malformed_referenced_tunnel_id_prevents_key_acquisition() -> eyre::Result<()> {
    reject_referenced_tunnel_id(None, "synthetic-invalid-tunnel-id").await
}

#[tokio::test]
async fn explicit_tunnel_id_mismatch_prevents_key_acquisition() -> eyre::Result<()> {
    reject_referenced_tunnel_id(Some(tunnel_id()), referenced_tunnel_id()).await
}
