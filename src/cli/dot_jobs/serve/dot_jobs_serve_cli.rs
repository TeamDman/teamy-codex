use super::super::dot_jobs_cli::CALLER_TOKEN_ENV;
use super::super::dot_jobs_cli::required_env;
use crate::cli::output::CliOutput;
use crate::dot_jobs::DotJobServer;
use crate::dot_jobs::HttpsWebhookDelivery;
use arbitrary::Arbitrary;
use eyre::Context;
use eyre::bail;
use facet::Facet;
use figue as args;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use teamy_cancellation::CancellationScope;
use tokio::net::TcpListener;

/// Start the dedicated Dot jobs service on loopback.
#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotJobsServeArgs {
    /// Numeric loopback socket address, defaulting to 127.0.0.1:8797.
    #[facet(args::named)]
    #[arbitrary(default)]
    pub listen: Option<String>,

    /// Existing private file for the connector's subscription state.
    #[facet(args::named)]
    pub subscription_file: String,
}

impl DotJobsServeArgs {
    pub(in crate::cli::dot_jobs) async fn invoke(
        self,
        cancellation: CancellationScope,
    ) -> eyre::Result<CliOutput> {
        let address = self
            .listen
            .as_deref()
            .unwrap_or("127.0.0.1:8797")
            .parse::<SocketAddr>()
            .wrap_err("--listen must be a numeric loopback socket address")?;
        if !address.ip().is_loopback() {
            bail!("Dot jobs serve is restricted to loopback");
        }
        let caller = required_env(CALLER_TOKEN_ENV)?;
        let connector = required_env("TEAMY_DOT_JOBS_CONNECTOR_TOKEN")?;
        let server = DotJobServer::new(
            &caller,
            &connector,
            PathBuf::from(self.subscription_file),
            Arc::new(HttpsWebhookDelivery),
        )?;
        let listener = TcpListener::bind(address)
            .await
            .wrap_err("could not bind the Dot jobs loopback listener")?;
        let address = listener.local_addr()?;
        tracing::info!(%address, "Dot jobs service listening");
        axum::serve(listener, server.router())
            .with_graceful_shutdown(cancellation.cancelled())
            .await
            .wrap_err("Dot jobs service stopped with an error")?;
        Ok(CliOutput::none(None))
    }
}
