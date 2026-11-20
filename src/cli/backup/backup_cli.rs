use super::BackupCommand;
use crate::cli::backup::status::BackupStatusArgs;
use crate::cli::global_args::GlobalArgs;
use crate::cli::output::CliOutput;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;
use teamy_cancellation::CancellationScope;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct BackupArgs {
    #[facet(args::subcommand)]
    pub command: BackupCommand,
}

impl BackupArgs {
    /// # Errors
    ///
    /// Returns an error when the selected backup command cannot read or write
    /// the configured Codex backup.
    pub fn invoke(
        self,
        global_args: &GlobalArgs,
        cancellation: &CancellationScope,
    ) -> eyre::Result<CliOutput> {
        match self.command {
            BackupCommand::Now(args) => args.invoke(global_args, cancellation),
            BackupCommand::Dir(args) => args.invoke(global_args),
            BackupCommand::Status(_) => BackupStatusArgs::invoke(global_args),
        }
    }
}
