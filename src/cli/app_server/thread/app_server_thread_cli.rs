use super::AppServerThreadCommand;
use crate::cli::global_args::GlobalArgs;
use crate::cli::output::CliOutput;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;
use teamy_cancellation::CancellationScope;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct AppServerThreadArgs {
    #[facet(args::subcommand)]
    pub command: AppServerThreadCommand,
}

impl AppServerThreadArgs {
    /// # Errors
    ///
    /// Returns an error if the selected app-server thread operation fails.
    pub async fn invoke(
        self,
        global_args: &GlobalArgs,
        cancellation: CancellationScope,
    ) -> eyre::Result<CliOutput> {
        match self.command {
            AppServerThreadCommand::List(args) => args.invoke(global_args, cancellation).await,
            AppServerThreadCommand::Start(args) => args.invoke(global_args, cancellation).await,
            AppServerThreadCommand::Resume(args) => args.invoke(global_args, cancellation).await,
        }
    }
}
