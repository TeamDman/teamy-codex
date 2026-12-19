use super::DotGate1Command;
use crate::cli::output::CliOutput;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotGate1Args {
    #[facet(args::subcommand)]
    pub command: DotGate1Command,
}

impl DotGate1Args {
    /// # Errors
    /// Returns an error when the requested configuration operation fails.
    pub fn invoke(self) -> eyre::Result<CliOutput> {
        match self.command {
            DotGate1Command::Config(args) => args.invoke(),
        }
    }
}
