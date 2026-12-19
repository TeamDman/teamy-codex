use super::super::dot_jobs_cli::CALLER_TOKEN_ENV;
use super::super::dot_jobs_cli::required_env;
use crate::cli::output::CliOutput;
use crate::dot_jobs::DotJobServer;
use crate::dot_jobs::HttpsWebhookDelivery;
use crate::dot_jobs::excerpt_bridge;
use arbitrary::Arbitrary;
use eyre::Context;
use eyre::bail;
use facet::Facet;
use figue as args;
use std::net::Ipv4Addr;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use teamy_cancellation::CancellationScope;
use teamy_dot_bridge_protocol::valid_local_address;
use tokio::net::TcpListener;

const DEFAULT_LISTEN_PORT: u16 = 8797;

/// Start the dedicated Dot jobs service on loopback.
#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotJobsServeArgs {
    /// Numeric loopback socket address. Defaults to 127.0.0.1:8797 (use 127.0.0.1:0 for an OS-chosen port).
    #[facet(args::named)]
    #[arbitrary(default)]
    pub listen: Option<String>,

    /// Existing private file for the connector's subscription state.
    #[facet(args::named)]
    pub subscription_file: String,

    /// Dedicated local Vox address. Enables only the authenticated excerpt tool catalogue.
    #[facet(args::named)]
    #[arbitrary(default)]
    pub excerpt_vox: Option<String>,
}

impl DotJobsServeArgs {
    pub(in crate::cli::dot_jobs) async fn invoke(
        self,
        cancellation: CancellationScope,
    ) -> eyre::Result<CliOutput> {
        let address = self
            .listen
            .as_deref()
            .map(str::parse::<SocketAddr>)
            .transpose()
            .wrap_err("--listen must be a numeric loopback socket address")?
            .unwrap_or_else(|| SocketAddr::from((Ipv4Addr::LOCALHOST, DEFAULT_LISTEN_PORT)));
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
        let server = if self.excerpt_vox.is_some() {
            server.with_excerpt_mode()
        } else {
            server
        };
        if let Some(ref endpoint) = self.excerpt_vox
            && !valid_local_address(endpoint)
        {
            bail!("--excerpt-vox requires a local Vox address");
        }
        let listener = TcpListener::bind(address)
            .await
            .wrap_err("could not bind the Dot jobs loopback listener")?;
        let address = listener.local_addr()?;
        tracing::info!(%address, "Dot jobs service listening");
        let http = async {
            axum::serve(listener, server.router())
                .with_graceful_shutdown(cancellation.cancelled())
                .await
                .wrap_err("Dot jobs service stopped with an error")
        };
        if let Some(endpoint) = self.excerpt_vox {
            tokio::select! {
                result = http => result?,
                result = excerpt_bridge::serve(endpoint, server.clone()) => result?,
            }
        } else {
            http.await?;
        }
        Ok(CliOutput::none(None))
    }
}
