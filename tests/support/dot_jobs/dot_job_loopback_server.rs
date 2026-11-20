use std::io;
use std::time::Duration;
use teamy_codex::dot_jobs::DotJobServer;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::timeout;

pub(crate) struct DotJobLoopbackServer {
    pub(crate) endpoint: String,
    shutdown: oneshot::Sender<()>,
    serving: JoinHandle<io::Result<()>>,
}

impl DotJobLoopbackServer {
    pub(crate) async fn start(server: DotJobServer) -> eyre::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let endpoint = format!("http://{}", listener.local_addr()?);
        let (shutdown, shutdown_signal) = oneshot::channel();
        let serving = tokio::spawn(async move {
            axum::serve(listener, server.router())
                .with_graceful_shutdown(async move {
                    drop(shutdown_signal.await);
                })
                .await
        });
        Ok(Self {
            endpoint,
            shutdown,
            serving,
        })
    }

    pub(crate) async fn stop(self) -> eyre::Result<()> {
        self.shutdown.send(()).expect("signal shutdown");
        timeout(Duration::from_secs(5), self.serving).await???;
        Ok(())
    }
}
