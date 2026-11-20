use super::ThreadCommand;
use crate::cli::global_args::GlobalArgs;
use crate::cli::output::CliOutput;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;
use teamy_cancellation::CancellationScope;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct ThreadArgs {
    #[facet(args::subcommand)]
    pub command: ThreadCommand,
}

impl ThreadArgs {
    /// # Errors
    ///
    /// Returns an error when the selected thread command cannot inspect Codex state.
    pub async fn invoke(
        self,
        global_args: &GlobalArgs,
        cancellation: CancellationScope,
    ) -> eyre::Result<CliOutput> {
        match self.command {
            ThreadCommand::Inventory(args) => args.invoke(global_args),
            ThreadCommand::List(args) => args.invoke(global_args, cancellation).await,
            ThreadCommand::Message(args) => args.invoke(global_args),
        }
    }
}
