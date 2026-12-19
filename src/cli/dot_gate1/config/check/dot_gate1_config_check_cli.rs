use crate::cli::output::CliOutput;
use crate::dot_gate1_config::Gate1BrokerConfigPath;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;
use std::path::PathBuf;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotGate1ConfigCheckArgs {
    /// Alternate Broker settings path.
    #[facet(args::named, sensitive)]
    broker_config: Option<PathBuf>,
}

impl DotGate1ConfigCheckArgs {
    pub(crate) fn invoke(self) -> eyre::Result<CliOutput> {
        let path = Gate1BrokerConfigPath::resolve(self.broker_config)?;
        let status = path.status()?;
        eyre::ensure!(
            status.account_configured && status.runtime_key_ref_configured,
            "Broker references are not configured"
        );
        Ok(CliOutput::facet(status, None))
    }
}
