//! OAuth-free wake-up over the private, Broker-leased tunnel. This module
//! deliberately has no reference to the excerpt service or transcript queue.

use super::DotJobServer;
use super::HttpsWebhookDelivery;
use super::push::Push;
use super::wake_settings::WakeSettings;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use hyper::server::conn::http1;
use hyper_util::rt::TokioIo;
use hyper_util::service::TowerToHyperService;
use reqwest::redirect::Policy;
use std::env;
use std::fs;
use std::io::ErrorKind;
use std::io::Write;
use std::net::IpAddr;
use std::net::Ipv4Addr;
use std::path::Path;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use teamy_dot_bridge_protocol::WakeState;
use teamy_dot_bridge_protocol::managed::Endpoint;
use tokio::io::AsyncBufReadExt;
use tokio::io::BufReader;
use tokio::net::TcpListener;
use tokio::process::Child;
use tokio::process::ChildStdin;
use tokio::process::Command;
use tokio::sync::Mutex;
use tokio::sync::oneshot;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::task::JoinSet;
use tokio::time::Instant;
use tokio::time::sleep_until;
use tokio::time::timeout;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::crypto::ring;
use tokio_rustls::rustls::pki_types::PrivatePkcs8KeyDer;
use uuid::Uuid;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Realistic human-approval window while waiting for 1Password unlock and Teamy Broker prompts.
const STARTUP_WAIT_BUDGET: Duration = Duration::from_secs(600);
const STARTUP_POLL_INTERVAL: Duration = Duration::from_secs(1);
const ONLINE_POLL_INTERVAL: Duration = Duration::from_secs(5);

pub(super) fn allowed_callback(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && url.host_str().is_some_and(|host| {
            ["openai.com", "chatgpt.com"]
                .iter()
                .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
        })
}

struct Running {
    close: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

pub(super) struct Wake {
    pub(super) queue: DotJobServer,
    pub(super) push: Option<Push>,
    root_dir: PathBuf,
    phase: watch::Sender<WakeState>,
    running: Mutex<Option<Running>>,
}

impl Wake {
    pub fn configured(root_dir: PathBuf, dir: &Path) -> Self {
        if dir.join("inline").is_file() {
            Self {
                queue: DotJobServer::voice_push_only(Arc::new(HttpsWebhookDelivery)),
                push: Some(Push::new(dir.to_owned())),
                root_dir,
                phase: watch::channel(WakeState::Disabled).0,
                running: Mutex::new(None),
            }
        } else {
            Self {
                queue: DotJobServer::wake_only(Arc::new(HttpsWebhookDelivery)),
                push: None,
                root_dir,
                phase: watch::channel(WakeState::Disabled).0,
                running: Mutex::new(None),
            }
        }
    }

    pub async fn state(&self) -> WakeState {
        let phase = *self.phase.borrow();
        if phase != WakeState::WaitingForSubscription {
            return phase;
        }
        let active_id = {
            let store = self.queue.subscriptions.lock().await;
            let Some((sub, _)) = store.active() else {
                return phase;
            };
            sub.id.clone()
        };
        match &self.push {
            None => WakeState::Ready,
            Some(push) if push.verified(&active_id).await => WakeState::PushReady,
            Some(_) => WakeState::AwaitingApproval,
        }
    }

    pub async fn send(&self) -> Option<String> {
        match self.state().await {
            WakeState::Ready => self.queue.send_synthetic().await,
            WakeState::AwaitingApproval | WakeState::PushReady => {
                self.push.as_ref()?.check(&self.queue).await
            }
            _ => None,
        }
    }

    pub async fn start(&self, endpoint: Endpoint) -> WakeState {
        let mut running = self.running.lock().await;
        if running.as_ref().is_some_and(|run| !run.task.is_finished()) {
            drop(running);
            return self.state().await;
        }
        let dir = self.root_dir.join(&endpoint.connection);
        if !dir.join("wake.json").is_file() {
            return WakeState::Disabled;
        }
        self.phase.send_replace(WakeState::Starting);
        let (close, rx) = oneshot::channel();
        let queue = self.queue.clone();
        let phase = self.phase.clone();
        let root_dir = self.root_dir.clone();
        let connection = endpoint.connection.clone();
        let task = tokio::spawn(async move {
            if let Err(error) =
                supervise(queue, phase.clone(), root_dir.clone(), dir, endpoint, rx).await
            {
                tracing::warn!(%error, "Dot wake supervisor exited with error");
            }
            phase.send_replace(if root_dir.join(&connection).join("wake.json").exists() {
                WakeState::Unavailable
            } else {
                WakeState::Disabled
            });
        });
        *running = Some(Running { close, task });
        WakeState::Starting
    }

    pub async fn stop(&self) {
        if let Some(run) = self.running.lock().await.take() {
            let _ignored = run.close.send(());
            if let Err(error) = run.task.await {
                tracing::warn!(%error, "Dot wake supervisor task join failed");
            }
        }
    }
}

struct PublicFiles {
    cert: PathBuf,
    health: PathBuf,
}

impl Drop for PublicFiles {
    fn drop(&mut self) {
        for path in [&self.cert, &self.health] {
            if let Err(error) = fs::remove_file(path)
                && error.kind() != ErrorKind::NotFound
            {
                tracing::warn!(path = %path.display(), %error, "could not remove temporary wake file");
            }
        }
    }
}

// Write only the public certificate for the official client's additive CA
// bundle. The generated private key never leaves this process.
fn tls(path: &Path) -> Result<TlsAcceptor> {
    let identity = rcgen::generate_simple_self_signed(vec![Ipv4Addr::LOCALHOST.to_string()])?;
    let key = PrivatePkcs8KeyDer::from(identity.signing_key.serialize_der());
    let cfg = ServerConfig::builder_with_provider(Arc::new(ring::default_provider()))
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(vec![identity.cert.der().clone()], key.into())?;
    fs::File::create_new(path)
        .wrap_err_with(|| format!("could not create temporary wake cert at {}", path.display()))?
        .write_all(identity.cert.pem().as_bytes())?;
    Ok(TlsAcceptor::from(Arc::new(cfg)))
}

async fn gateway(listener: TcpListener, acceptor: TlsAcceptor, queue: DotJobServer) -> Result<()> {
    let router = queue.router();
    let mut tasks = JoinSet::new();
    loop {
        tokio::select! {
            Some(_) = tasks.join_next(), if !tasks.is_empty() => {}
            result = listener.accept() => {
                let (stream, peer) = result?;
                if !peer.ip().is_loopback() || tasks.len() >= 32 {
                    continue;
                }
                let tls = acceptor.clone();
                let service = TowerToHyperService::new(router.clone());
                tasks.spawn(async move {
                    let _ = timeout(Duration::from_secs(30), async {
                        match tls.accept(stream).await {
                            Ok(secure) => {
                                if let Err(error) = http1::Builder::new()
                                    .serve_connection(TokioIo::new(secure), service)
                                    .await
                                {
                                    tracing::debug!(%error, "loopback wake HTTPS connection ended");
                                }
                            }
                            Err(error) => {
                                tracing::debug!(%error, "loopback wake TLS handshake failed");
                            }
                        }
                    })
                    .await;
                });
            }
        }
    }
}

async fn ready(health: &Path, client: &reqwest::Client) -> bool {
    let Ok(raw) = fs::read_to_string(health) else {
        return false;
    };
    let Ok(mut url) = reqwest::Url::parse(raw.trim()) else {
        return false;
    };
    if url.scheme() != "http"
        || url.host_str().and_then(|s| s.parse::<IpAddr>().ok()) != Some(Ipv4Addr::LOCALHOST.into())
        || url.port().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
    {
        return false;
    }
    url.set_path("/readyz");
    client
        .get(url)
        .send()
        .await
        .is_ok_and(|response| response.status().is_success())
}

pub(super) fn runner() -> Result<PathBuf> {
    let helper = env::current_exe().wrap_err("could not locate current teamy-codex executable")?;
    ensure!(cfg!(windows), "managed Dot wake tunnels require Windows");
    Ok(helper)
}

async fn terminate_and_reap(child: &mut Child) {
    if timeout(Duration::from_secs(5), child.wait()).await.is_ok() {
        return;
    }
    tracing::warn!("wake helper did not exit gracefully within 5s; terminating");
    if let Err(error) = child.start_kill() {
        tracing::warn!(%error, "could not send kill to wake helper");
    }
    if timeout(Duration::from_secs(5), child.wait()).await.is_err() {
        tracing::warn!("timed out reaping wake helper after termination");
    }
}

fn spawn_wake_helper(
    helper: &Path,
    root_dir: &Path,
    connection: &str,
    attempt: Uuid,
    port: u16,
) -> Result<(Child, ChildStdin, Option<JoinHandle<()>>)> {
    let mut cmd = Command::new(helper);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let mut child = cmd
        .args([
            "--log-filter",
            "warn",
            "dot-gate1",
            "wake",
            "--connection",
            connection,
            "--instance",
            &attempt.to_string(),
            "--port",
            &port.to_string(),
            "--config-dir",
        ])
        .arg(root_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .wrap_err("could not spawn teamy-codex dot-gate1 wake helper")?;
    let input = child
        .stdin
        .take()
        .ok_or_else(|| eyre!("wake supervision pipe unavailable"))?;
    let stderr_task = child.stderr.take().map(|stderr| {
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    tracing::warn!(helper_stderr = trimmed, "Dot wake helper diagnostic");
                }
            }
        })
    });
    Ok((child, input, stderr_task))
}

async fn supervise(
    queue: DotJobServer,
    phase: watch::Sender<WakeState>,
    root_dir: PathBuf,
    dir: PathBuf,
    endpoint: Endpoint,
    mut close: oneshot::Receiver<()>,
) -> Result<()> {
    let _settings = WakeSettings::load(&dir)?;
    // Allocate a fresh attempt UUID so stale files from an interrupted run cannot wedge reconnects.
    let attempt = Uuid::new_v4();
    let files = PublicFiles {
        cert: dir.join(format!("{attempt}.pem")),
        health: dir.join(format!("{attempt}.url")),
    };
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let port = listener.local_addr()?.port();
    let acceptor = tls(&files.cert)?;
    let helper = runner()?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(1))
        .build()?;
    let (mut child, input, stderr_task) =
        spawn_wake_helper(&helper, &root_dir, &endpoint.connection, attempt, port)?;
    let serve = gateway(listener, acceptor, queue);
    tokio::pin!(serve);
    let started = Instant::now();
    let mut next_check = Instant::now() + STARTUP_POLL_INTERVAL;
    let mut consecutive_failures = 0_u32;
    let mut online = false;
    loop {
        tokio::select! {
            _ = &mut close => break,
            gateway_result = &mut serve => {
                if let Err(error) = gateway_result {
                    tracing::warn!(%error, "loopback wake gateway stopped with error");
                }
                break;
            }
            exit = child.wait() => {
                match exit {
                    Ok(status) => tracing::info!(%status, "Dot wake helper exited"),
                    Err(error) => tracing::warn!(%error, "waiting on Dot wake helper failed"),
                }
                drop(input);
                if let Some(task) = stderr_task {
                    let _ = timeout(Duration::from_secs(1), task).await;
                }
                return Ok(());
            }
            () = sleep_until(next_check) => {
                if !dir.join("wake.json").exists() {
                    break;
                }
                if ready(&files.health, &client).await {
                    online = true;
                    consecutive_failures = 0;
                    phase.send_replace(WakeState::WaitingForSubscription);
                    next_check = Instant::now() + ONLINE_POLL_INTERVAL;
                } else {
                    consecutive_failures += 1;
                    if online {
                        if consecutive_failures >= 2 {
                            phase.send_replace(WakeState::Unavailable);
                        }
                        if consecutive_failures >= 4 {
                            tracing::warn!("Dot wake tunnel failed repeated health checks; stopping");
                            break;
                        }
                        next_check = Instant::now() + ONLINE_POLL_INTERVAL;
                    } else if started.elapsed() >= STARTUP_WAIT_BUDGET {
                        tracing::warn!("Dot wake tunnel did not become ready within startup budget");
                        break;
                    } else {
                        next_check = Instant::now() + STARTUP_POLL_INTERVAL;
                    }
                }
            }
        }
    }
    drop(input);
    terminate_and_reap(&mut child).await;
    if let Some(task) = stderr_task {
        let _ = timeout(Duration::from_secs(1), task).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dot_jobs::WebhookDelivery;
    use crate::dot_jobs::WebhookSubscription;
    use crate::dot_jobs::mcp;
    use axum::body::to_bytes;
    use axum::extract::State;
    use axum::http::HeaderMap;
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use chrono::TimeDelta;
    use chrono::Utc;
    use sha2::Digest;
    use sha2::Sha256;
    use std::pin::Pin;
    use std::sync::atomic::AtomicUsize;
    use std::sync::atomic::Ordering;
    use teamy_dot_bridge_protocol::ExcerptState;
    use teamy_dot_bridge_protocol::MAX_EXCERPT_BYTES;
    use teamy_dot_bridge_protocol::Receipt;
    use teamy_dot_bridge_protocol::Rejection;
    use teamy_dot_bridge_protocol::SubmitExcerpt;
    use tokio::sync::Notify;
    use tokio::sync::mpsc;

    struct Offline(Arc<AtomicUsize>, mpsc::UnboundedSender<Vec<u8>>);

    impl WebhookDelivery for Offline {
        fn verify<'a>(
            &'a self,
            _: &'a WebhookSubscription,
        ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
            Box::pin(async {
                self.0.fetch_add(1, Ordering::SeqCst);
                Ok(())
            })
        }

        fn deliver<'a>(
            &'a self,
            _: &'a WebhookSubscription,
            _: &'a str,
            body: &'a [u8],
        ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
            Box::pin(async move {
                self.1.send(body.to_vec())?;
                Ok(())
            })
        }
    }

    struct SlowVerifyWebhook {
        entered: Arc<Notify>,
        release: Arc<Notify>,
    }

    impl WebhookDelivery for SlowVerifyWebhook {
        fn verify<'a>(
            &'a self,
            _: &'a WebhookSubscription,
        ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
            Box::pin(async {
                self.entered.notify_one();
                self.release.notified().await;
                Ok(())
            })
        }

        fn deliver<'a>(
            &'a self,
            _: &'a WebhookSubscription,
            _: &'a str,
            _: &'a [u8],
        ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
            Box::pin(async { Ok(()) })
        }
    }

    fn make_subscription(name: &str) -> Result<WebhookSubscription> {
        WebhookSubscription::new(
            name.to_owned(),
            format!("https://{}.openai.com/", Uuid::new_v4()).parse()?,
            &format!(
                "whsec_{}",
                STANDARD.encode(Uuid::new_v4().simple().to_string())
            ),
        )
    }

    async fn setup_verified_push()
    -> Result<(PathBuf, Wake, mpsc::UnboundedReceiver<Vec<u8>>, String)> {
        let root = env::temp_dir().join(format!("teamy-wake-test-{}", Uuid::new_v4()));
        let dir = root.join(Uuid::new_v4().to_string());
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("inline"), "push-v1")?;
        fs::write(dir.join("wake.json"), "{}")?;
        let (tx, mut sent) = mpsc::unbounded_channel();
        let mut wake = Wake::configured(root.clone(), &dir);
        wake.queue.webhook = Arc::new(Offline(Arc::new(AtomicUsize::new(0)), tx));
        let expires = Utc::now() + TimeDelta::minutes(5);
        wake.queue
            .subscriptions
            .lock()
            .await
            .replace(Some((make_subscription("first")?, expires)))?;
        wake.phase.send_replace(WakeState::WaitingForSubscription);
        let id = wake.send().await.unwrap();
        let check = String::from_utf8(sent.try_recv()?)?;
        let marker = check
            .split("Marker ")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
            .to_owned();
        assert_ne!(marker, id);
        let push = wake.push.as_ref().unwrap();
        assert!(!push.confirm(&wake.queue, &id).await);
        assert!(push.confirm(&wake.queue, &marker).await);
        assert!(!push.confirm(&wake.queue, &marker).await);
        assert_eq!(wake.state().await, WakeState::PushReady);
        Ok((root, wake, sent, marker))
    }

    #[tokio::test]
    async fn only_latest_unexpired_receipt_for_active_recipient_can_verify() -> Result<()> {
        let (root, wake, mut sent, used) = setup_verified_push().await?;
        let queue = &wake.queue;
        let push = wake.push.as_ref().unwrap();
        let expires = Utc::now() + TimeDelta::minutes(5);
        let change = |name| async move {
            queue
                .subscriptions
                .lock()
                .await
                .replace(Some((make_subscription(name)?, expires)))
        };
        change("second").await?;
        assert_eq!(wake.state().await, WakeState::AwaitingApproval);
        assert!(!push.confirm(queue, &used).await);
        let mut receive = || -> Result<String> {
            let payload = String::from_utf8(sent.try_recv()?)?;
            let marker = payload
                .split_once("Marker ")
                .unwrap()
                .1
                .split('"')
                .next()
                .unwrap();
            Ok(Uuid::parse_str(marker)?.to_string())
        };
        let _first = wake.send().await.unwrap();
        let old = receive()?;
        let id = wake.send().await.unwrap();
        let latest = receive()?;
        for invalid in ["wrong", &id, &old] {
            assert!(!push.confirm(queue, invalid).await);
            assert_eq!(wake.state().await, WakeState::AwaitingApproval);
        }
        push.expire_test_receipt().await;
        assert!(!push.confirm(queue, &latest).await);
        assert_eq!(wake.state().await, WakeState::AwaitingApproval);

        let _id = wake.send().await.unwrap();
        let replaced = receive()?;
        change("third").await?;
        assert!(!push.confirm(queue, &replaced).await);
        assert_eq!(wake.state().await, WakeState::AwaitingApproval);
        let _id = wake.send().await.unwrap();
        let fresh = receive()?;
        assert!(push.confirm(queue, &fresh).await);
        assert_eq!(wake.state().await, WakeState::PushReady);
        assert!(!push.confirm(queue, &fresh).await);
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[tokio::test]
    async fn push_requires_receipt_and_never_offers_fetch() -> Result<()> {
        let root = env::temp_dir().join(format!("teamy-wake-unverified-{}", Uuid::new_v4()));
        let dir = root.join(Uuid::new_v4().to_string());
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("inline"), "push-v1")?;
        fs::write(dir.join("wake.json"), "{}")?;
        let (tx, mut sent) = mpsc::unbounded_channel();
        let mut wake = Wake::configured(root.clone(), &dir);
        wake.queue.webhook = Arc::new(Offline(Arc::new(AtomicUsize::new(0)), tx));
        let expires = Utc::now() + TimeDelta::minutes(5);
        wake.queue
            .subscriptions
            .lock()
            .await
            .replace(Some((make_subscription("first")?, expires)))?;
        wake.phase.send_replace(WakeState::WaitingForSubscription);
        let push = wake.push.as_ref().unwrap();
        let item = SubmitExcerpt {
            batch_id: Uuid::new_v4().to_string(),
            session_id: Uuid::new_v4().to_string(),
            sequence: 1,
            text: format!("Generated test words {}", Uuid::new_v4()),
        };
        assert_eq!(wake.state().await, WakeState::AwaitingApproval);
        assert_eq!(
            push.submit(&wake.queue, item).await,
            Receipt::Rejected(Rejection::Unavailable)
        );
        let _ = sent.try_recv().unwrap_err();
        for method in ["tools/list", "tools/call"] {
            let body = format!(
                r#"{{"jsonrpc":"2.0","id":1,"method":"{method}","params":{{"name":"list_queued_jobs","arguments":{{}}}}}}"#
            );
            let response =
                mcp::handle(State(wake.queue.clone()), HeaderMap::default(), body.into()).await;
            let raw = String::from_utf8(to_bytes(response.into_body(), 4096).await?.to_vec())?;
            assert!(raw.contains(if method == "tools/list" {
                r#""tools":[]"#
            } else {
                "-32601"
            }));
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[tokio::test]
    async fn voice_push_accepts_sequences_beyond_ten_and_preserves_conflicts() -> Result<()> {
        let (root, wake, mut sent, marker) = setup_verified_push().await?;
        let queue = &wake.queue;
        let push = wake.push.as_ref().unwrap();
        let session_id = Uuid::new_v4().to_string();
        let mut item = SubmitExcerpt {
            batch_id: Uuid::new_v4().to_string(),
            session_id: session_id.clone(),
            sequence: 1,
            text: format!("Generated test words {}", Uuid::new_v4()),
        };
        for _ in 0..2 {
            assert_eq!(
                push.submit(queue, item.clone()).await,
                Receipt::Accepted(ExcerptState::Delivered)
            );
        }
        let body = String::from_utf8(sent.try_recv()?)?;
        assert!(body.contains(&item.text) && body.contains(r#""kind":"voice""#));
        assert!(!body.contains(&marker));
        item.text.push('!');
        assert_eq!(
            push.submit(queue, item.clone()).await,
            Receipt::Rejected(Rejection::Conflict)
        );
        assert_eq!(
            push.submit(
                queue,
                SubmitExcerpt {
                    batch_id: Uuid::new_v4().to_string(),
                    session_id: session_id.clone(),
                    sequence: 0,
                    text: "zero sequence".to_owned(),
                },
            )
            .await,
            Receipt::Rejected(Rejection::Invalid)
        );
        assert_eq!(
            push.submit(
                queue,
                SubmitExcerpt {
                    batch_id: Uuid::new_v4().to_string(),
                    session_id: session_id.clone(),
                    sequence: 2,
                    text: "x".repeat(MAX_EXCERPT_BYTES + 1),
                },
            )
            .await,
            Receipt::Rejected(Rejection::Invalid)
        );
        for sequence in 2..=25_u32 {
            let text = format!("Generated sequence {sequence}");
            assert_eq!(
                push.submit(
                    queue,
                    SubmitExcerpt {
                        batch_id: Uuid::new_v4().to_string(),
                        session_id: session_id.clone(),
                        sequence,
                        text: text.clone(),
                    },
                )
                .await,
                Receipt::Accepted(ExcerptState::Delivered)
            );
            let event = String::from_utf8(sent.try_recv()?)?;
            assert!(event.contains(&format!(r#""sequence":{sequence}"#)) && event.contains(&text));
        }
        assert_eq!(
            push.submit(
                queue,
                SubmitExcerpt {
                    batch_id: Uuid::new_v4().to_string(),
                    session_id,
                    sequence: 11,
                    text: "duplicate sequence".to_owned(),
                },
            )
            .await,
            Receipt::Rejected(Rejection::Conflict)
        );
        assert_eq!(queue.queued_jobs().len(), 0);
        let _ = sent.try_recv().unwrap_err();
        let expires = Utc::now() + TimeDelta::minutes(5);
        queue
            .subscriptions
            .lock()
            .await
            .replace(Some((make_subscription("changed")?, expires)))?;
        assert_eq!(wake.state().await, WakeState::AwaitingApproval);
        assert_eq!(
            push.submit(queue, item).await,
            Receipt::Rejected(Rejection::Unavailable)
        );
        let _ = sent.try_recv().unwrap_err();
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[tokio::test]
    async fn wake_state_does_not_falsely_disarm_during_subscription_verification() -> Result<()> {
        let root = env::temp_dir().join(format!("teamy-wake-lock-{}", Uuid::new_v4()));
        let dir = root.join(Uuid::new_v4().to_string());
        fs::create_dir_all(&dir)?;
        let entered = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let mut wake = Wake::configured(root.clone(), &dir);
        wake.queue.webhook = Arc::new(SlowVerifyWebhook {
            entered: Arc::clone(&entered),
            release: Arc::clone(&release),
        });
        let nonce = Uuid::new_v4();
        let secret = STANDARD.encode(Uuid::new_v4().simple().to_string());
        let url = format!("https://{nonce}.openai.com/");
        let sub_id = format!(
            "sub_{:x}",
            Sha256::digest(format!("dot-test-connector\ndot_job.queued\n{url}\n{{}}"))
        );
        let expires = Utc::now() + TimeDelta::minutes(5);
        wake.queue.subscriptions.lock().await.replace(Some((
            WebhookSubscription::new(sub_id, url.parse()?, &format!("whsec_{secret}"))?,
            expires,
        )))?;
        wake.phase.send_replace(WakeState::WaitingForSubscription);

        let rotated = STANDARD.encode(Uuid::new_v4().simple().to_string());
        let params = format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"events/subscribe","params":{{"name":"dot_job.queued","arguments":{{}},"delivery":{{"mode":"webhook","url":"{url}","secret":"whsec_{rotated}"}}}}}}"#
        );
        let queue_clone = wake.queue.clone();
        let refresh = tokio::spawn(async move {
            mcp::handle(State(queue_clone), HeaderMap::default(), params.into()).await
        });
        entered.notified().await;
        assert_eq!(wake.state().await, WakeState::Ready);
        release.notify_one();
        let _ = refresh.await?;
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[tokio::test]
    async fn isolated_tls_wake_never_accepts_transcript_or_queue_commands() -> Result<()> {
        let count = Arc::new(AtomicUsize::new(0));
        let (tx, mut events) = mpsc::unbounded_channel();
        let queue = DotJobServer::wake_only(Arc::new(Offline(Arc::clone(&count), tx)));
        let cert = env::temp_dir().join(format!("{}.pem", Uuid::new_v4()));
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let endpoint = format!("https://{}", listener.local_addr()?);
        let task = tokio::spawn(gateway(listener, tls(&cert)?, queue.clone()));
        let bytes = fs::read(&cert)?;
        fs::remove_file(cert)?;
        assert!(!String::from_utf8_lossy(&bytes).contains("PRIVATE KEY"));
        let client = reqwest::Client::builder()
            .no_proxy()
            .add_root_certificate(reqwest::Certificate::from_pem(&bytes)?)
            .timeout(Duration::from_secs(3))
            .build()?;
        let call = |method: &str, params: &str| {
            client.post(format!("{endpoint}/mcp")).body(format!(
                r#"{{"jsonrpc":"2.0","id":1,"method":"{method}","params":{params}}}"#
            ))
        };
        let tools = call("tools/list", "{}").send().await?.text().await?;
        assert!(tools.contains("list_queued_jobs"));
        for name in ["claim_job", "complete_job", "read_excerpt"] {
            assert!(!tools.contains(name));
            let reply = call(
                "tools/call",
                &format!(r#"{{"name":"{name}","arguments":{{}}}}"#),
            )
            .send()
            .await?
            .text()
            .await?;
            assert!(reply.contains("-32601"));
        }
        assert_eq!(
            client
                .post(format!("{endpoint}/jobs"))
                .send()
                .await?
                .status(),
            404
        );
        assert!(queue.send_synthetic().await.is_none());
        let nonce = Uuid::new_v4();
        let secret = STANDARD.encode(Uuid::new_v4().simple().to_string());
        let params = |host: &str| {
            format!(
                r#"{{"name":"dot_job.queued","arguments":{{}},"delivery":{{"mode":"webhook","url":"https://{nonce}.{host}/","secret":"whsec_{secret}"}}}}"#
            )
        };
        let invalid = call("events/subscribe", &params("invalid"))
            .send()
            .await?
            .text()
            .await?;
        assert!(invalid.contains("-32602"));
        assert_eq!(count.load(Ordering::SeqCst), 0);
        let valid = call("events/subscribe", &params("openai.com"))
            .send()
            .await?
            .text()
            .await?;
        assert!(valid.contains("refreshBefore"));
        assert_eq!(count.load(Ordering::SeqCst), 1);
        let _ = events.try_recv().unwrap_err();
        let id = queue.send_synthetic().await.unwrap();
        let event = String::from_utf8(events.try_recv()?)?;
        assert!(event.contains(&format!(r#""data":{{"job_id":"{id}"}}"#)));
        assert!(!event.contains(&secret) && !event.contains("Synthetic Dot wake"));
        let _ = events.try_recv().unwrap_err();
        let _ = call("events/unsubscribe", &params("openai.com"))
            .send()
            .await?;
        assert!(queue.send_synthetic().await.is_none());
        task.abort();
        Ok(())
    }
}
