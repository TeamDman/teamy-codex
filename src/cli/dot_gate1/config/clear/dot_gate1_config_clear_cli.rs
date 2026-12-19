use crate::cli::output::CliOutput;
use crate::dot_gate1_config::Gate1BrokerConfigPath;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;
use std::path::PathBuf;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotGate1ConfigClearArgs {
    /// Local Broker config file. Defaults to the local app data directory.
    #[facet(args::named)]
    broker_config: Option<PathBuf>,
}

impl DotGate1ConfigClearArgs {
    /// # Errors
    /// Returns an error if the configuration path cannot be resolved or cleared.
    pub fn invoke(self) -> eyre::Result<CliOutput> {
        let path = Gate1BrokerConfigPath::resolve(self.broker_config)?;
        Ok(CliOutput::facet(path.clear()?, None))
    }
}
