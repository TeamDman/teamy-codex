use super::DotGate1ConfigCommand;
use crate::cli::output::CliOutput;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotGate1ConfigArgs {
    #[facet(args::subcommand)]
    pub command: DotGate1ConfigCommand,
}

impl DotGate1ConfigArgs {
    /// # Errors
    /// Returns an error when the config file cannot be read or changed.
    pub fn invoke(self) -> eyre::Result<CliOutput> {
        match self.command {
            DotGate1ConfigCommand::Check(args) => args.invoke(),
            DotGate1ConfigCommand::Set(args) => args.invoke(),
            DotGate1ConfigCommand::Show(args) => args.invoke(),
            DotGate1ConfigCommand::Clear(args) => args.invoke(),
        }
    }
}
