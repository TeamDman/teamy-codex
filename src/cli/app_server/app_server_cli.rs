use super::AppServerCommand;
use crate::cli::global_args::GlobalArgs;
use crate::cli::output::CliOutput;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;
use teamy_cancellation::CancellationScope;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct AppServerArgs {
    #[facet(args::subcommand)]
    pub command: AppServerCommand,
}

impl AppServerArgs {
    /// # Errors
    ///
    /// Returns an error if the selected app-server operation fails.
    pub async fn invoke(
        self,
        global_args: &GlobalArgs,
        cancellation: CancellationScope,
    ) -> eyre::Result<CliOutput> {
        match self.command {
            AppServerCommand::Thread(args) => args.invoke(global_args, cancellation).await,
        }
    }
}
