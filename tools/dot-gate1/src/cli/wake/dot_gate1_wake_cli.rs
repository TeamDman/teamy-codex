use crate::config::Gate1BrokerConfig;
use crate::tunnel::TunnelRunRequest;
use crate::wake_settings::WakeSettings;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use figue as args;
use teamy_broker_sdk::Client;
use tokio::io::AsyncReadExt;
use uuid::Uuid;

#[derive(Facet)]
pub(crate) struct DotGate1WakeArgs {
    /// Routing UUID of the selected wake connection.
    #[facet(args::named)]
    connection: String,
    /// Local daemon attempt UUID.
    #[facet(args::named)]
    instance: String,
    /// Ephemeral HTTPS listener on IPv4 loopback.
    #[facet(args::named)]
    port: u16,
}

fn parse_canonical_uuid(value: &str) -> eyre::Result<Uuid> {
    let parsed = Uuid::parse_str(value).map_err(|_| eyre!("invalid local wake identity"))?;
    ensure!(
        !parsed.is_nil() && parsed.to_string() == value,
        "invalid local wake identity"
    );
    Ok(parsed)
}

impl DotGate1WakeArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<()> {
        let connection = parse_canonical_uuid(&self.connection)?;
        let instance = parse_canonical_uuid(&self.instance)?;
        ensure!(self.port > 0, "invalid local wake port");
        let directory = dirs::config_local_dir()
            .ok_or_else(|| eyre!("local settings unavailable"))?
            .join("teamy-codex")
            .join("dot-bridge")
            .join(connection.to_string());
        let settings = WakeSettings::load(&directory)?;
        let config = Gate1BrokerConfig::read(&Gate1BrokerConfig::default_path()?)?
            .ok_or_else(|| eyre!("configure Broker references first"))?;
        let ca = directory.join(format!("{instance}.pem"));
        let health = directory.join(format!("{instance}.url"));
        ensure!(
            ca.is_file() && !health.exists(),
            "missing or stale wake endpoint"
        );
        // The daemon exclusively owns the write end of stdin. EOF also handles a daemon crash.
        let shutdown = async {
            let mut stdin = tokio::io::stdin();
            let mut buf = [0_u8; 1];
            let _ = stdin.read(&mut buf).await;
        };
        TunnelRunRequest::wake(
            &Client::new(None)?,
            config,
            settings.client,
            ca,
            health,
            self.port,
            shutdown,
        )
        .await
    }
}
