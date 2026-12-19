use crate::cli::output::CliOutput;
use crate::dot_gate1_config::Gate1BrokerConfigPath;
use crate::dot_gate1_config::Gate1BrokerConfigUpdate;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;
use std::fmt;
use std::path::PathBuf;

/// Save Gate 1 settings. Specify every field to replace a malformed config.
#[derive(Facet, Arbitrary, PartialEq)]
pub struct DotGate1ConfigSetArgs {
    /// Local Broker config file. Defaults to the local app data directory.
    #[facet(args::named, sensitive)]
    broker_config: Option<PathBuf>,

    /// Explicit 1Password account recognized by Teamy Broker.
    #[facet(args::named, sensitive)]
    account: Option<String>,

    /// 1Password field reference for the tunnel runtime API key.
    #[facet(args::named, sensitive)]
    runtime_key_ref: Option<String>,

    /// 1Password field reference for the tunnel ID.
    #[facet(args::named, sensitive)]
    tunnel_id_ref: Option<String>,

    /// Remove the stored tunnel ID reference and use an explicit ID when running.
    #[facet(args::named)]
    clear_tunnel_id_ref: bool,
}

impl fmt::Debug for DotGate1ConfigSetArgs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DotGate1ConfigSetArgs([redacted])")
    }
}

impl DotGate1ConfigSetArgs {
    /// # Errors
    /// Returns an error if the resulting configuration is invalid or cannot be saved.
    pub fn invoke(self) -> eyre::Result<CliOutput> {
        let path = Gate1BrokerConfigPath::resolve(self.broker_config)?;
        let status = path.update(Gate1BrokerConfigUpdate {
            account: self.account,
            runtime_key_ref: self.runtime_key_ref,
            tunnel_id_ref: self.tunnel_id_ref,
            clear_tunnel_id_ref: self.clear_tunnel_id_ref,
        })?;
        Ok(CliOutput::facet(status, None))
    }
}
