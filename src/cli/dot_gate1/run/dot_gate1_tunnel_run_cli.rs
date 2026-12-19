use crate::cli::output::CliOutput;
use crate::dot_gate1::TunnelRunRequest;
use crate::dot_gate1_config::Gate1BrokerConfig;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;
use std::path::PathBuf;
use teamy_broker_sdk::Client;
use teamy_cancellation::CancellationScope;

/// Run the approved Gate 1 tunnel while its Broker memory lease is valid.
#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotGate1TunnelRunArgs {
    /// Explicit tunnel ID, or expected ID when the config supplies a reference.
    #[facet(args::named)]
    #[arbitrary(default)]
    tunnel_id: Option<String>,

    /// Local Broker config file. Defaults to the Windows local app data directory.
    #[facet(args::named)]
    #[arbitrary(default)]
    broker_config: Option<PathBuf>,

    /// HTTPS origin of the approved test issuer. A 127.0.0.1 origin enables local OAuth forwarding.
    #[facet(args::named)]
    oauth_issuer: String,

    /// Absolute path to the official tunnel-client.exe.
    #[facet(args::named)]
    tunnel_client: PathBuf,

    /// Port of the local HTTPS MCP gateway.
    #[facet(args::named)]
    gateway_port: u16,

    /// Loopback health port. Omit for an ephemeral port.
    #[facet(args::named)]
    #[arbitrary(default)]
    health_port: Option<u16>,

    /// Absolute path to the CA bundle for the loopback HTTPS gateway.
    #[facet(args::named)]
    tls_ca_bundle: PathBuf,
}

impl DotGate1TunnelRunArgs {
    pub(crate) async fn invoke(self, cancellation: CancellationScope) -> eyre::Result<CliOutput> {
        let broker = Gate1BrokerConfig::load(self.broker_config.as_deref())?;
        let destination = TunnelRunRequest::destination(&self.tunnel_client)?;
        let client = Client::autostart()?;
        let status = client.ensure_running().await?;
        tracing::info!(
            running = status.running,
            "Teamy Broker ready for Gate 1 tunnel"
        );
        TunnelRunRequest::new(
            self.tunnel_id,
            self.oauth_issuer,
            self.tunnel_client,
            self.tls_ca_bundle,
            broker,
            destination,
            (self.gateway_port, self.health_port),
        )?
        .execute(&client, &cancellation)
        .await?;
        Ok(CliOutput::none(None))
    }
}
