use super::DotJobsConfigCommand;
use crate::cli::output::CliOutput;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotJobsConfigArgs {
    #[facet(args::subcommand)]
    pub command: DotJobsConfigCommand,
}

impl DotJobsConfigArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        match self.command {
            DotJobsConfigCommand::Set(args) => args.invoke(),
            DotJobsConfigCommand::Show(args) => args.invoke(),
            DotJobsConfigCommand::Check(args) => args.invoke().await,
            DotJobsConfigCommand::Clear(args) => args.invoke(),
        }
    }
}
