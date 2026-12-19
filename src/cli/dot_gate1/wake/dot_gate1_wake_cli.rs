use crate::cli::output::CliOutput;
use crate::dot_gate1::TunnelRunRequest;
use crate::dot_gate1_config::Gate1BrokerConfig;
use crate::dot_jobs::lifecycle;
use crate::dot_jobs::wake_settings::WakeSettings;
use arbitrary::Arbitrary;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use figue as args;
use std::path::PathBuf;
use teamy_broker_sdk::Client;
use teamy_cancellation::CancellationScope;
use tokio::io::AsyncReadExt;
use tokio::io::stdin;
use uuid::Uuid;

/// Run the Broker-managed Dot wake tunnel for an active local relay attempt.
#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotGate1WakeArgs {
    /// Routing UUID of the selected wake connection.
    #[facet(args::named)]
    connection: String,
    /// Local daemon attempt UUID.
    #[facet(args::named)]
    instance: String,
    /// Ephemeral HTTPS listener on IPv4 loopback.
    #[facet(args::named)]
    port: u16,
    /// Alternate settings directory for isolated relay state.
    #[facet(args::named)]
    #[arbitrary(default)]
    config_dir: Option<PathBuf>,
}

fn parse_canonical_uuid(value: &str) -> eyre::Result<Uuid> {
    let parsed = Uuid::parse_str(value).wrap_err("invalid local wake identity")?;
    ensure!(
        !parsed.is_nil() && parsed.to_string() == value,
        "invalid local wake identity"
    );
    Ok(parsed)
}

impl DotGate1WakeArgs {
    pub(crate) async fn invoke(self, cancellation: CancellationScope) -> eyre::Result<CliOutput> {
        let connection = parse_canonical_uuid(&self.connection)?;
        let instance = parse_canonical_uuid(&self.instance)?;
        ensure!(self.port > 0, "invalid local wake port");
        let directory = lifecycle::root_dir(self.config_dir)?.join(connection.to_string());
        let settings = WakeSettings::load(&directory)?;
        let config = Gate1BrokerConfig::read(&Gate1BrokerConfig::default_path()?)?
            .ok_or_else(|| eyre!("configure Broker references first"))?;
        let ca = directory.join(format!("{instance}.pem"));
        let health = directory.join(format!("{instance}.url"));
        ensure!(
            ca.is_file() && !health.exists(),
            "missing or stale wake endpoint"
        );
        // The daemon exclusively owns the write end of stdin. EOF handles a daemon crash.
        let shutdown = async {
            let mut input = stdin();
            let mut buf = [0_u8; 1];
            tokio::select! {
                () = cancellation.cancelled() => {}
                _ = input.read(&mut buf) => {}
            }
        };
        let client = Client::autostart()?;
        let status = client.ensure_running().await?;
        tracing::info!(
            running = status.running,
            "Teamy Broker ready for Dot wake tunnel"
        );
        TunnelRunRequest::wake(
            &client,
            config,
            settings.client,
            ca,
            health,
            self.port,
            shutdown,
        )
        .await?;
        Ok(CliOutput::none(None))
    }
}
