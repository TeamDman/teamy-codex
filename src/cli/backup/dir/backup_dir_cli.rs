use super::BackupDirCommand;
use crate::cli::backup::dir::show::BackupDirShowArgs;
use crate::cli::global_args::GlobalArgs;
use crate::cli::output::CliOutput;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct BackupDirArgs {
    #[facet(args::subcommand)]
    pub command: BackupDirCommand,
}

impl BackupDirArgs {
    /// # Errors
    ///
    /// Returns an error when the backup directory cannot be read or saved.
    pub fn invoke(self, global_args: &GlobalArgs) -> eyre::Result<CliOutput> {
        match self.command {
            BackupDirCommand::Set(args) => args.invoke(global_args),
            BackupDirCommand::Show(_) => BackupDirShowArgs::invoke(global_args),
        }
    }
}
