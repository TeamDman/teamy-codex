use super::ChatgptCommand;
use crate::cli::global_args::GlobalArgs;
use crate::cli::output::CliOutput;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct ChatgptArgs {
    #[facet(args::subcommand)]
    pub command: ChatgptCommand,
}

impl ChatgptArgs {
    /// # Errors
    ///
    /// Returns an error if the selected offline operation fails.
    pub fn invoke(self, global_args: &GlobalArgs) -> eyre::Result<CliOutput> {
        match self.command {
            ChatgptCommand::Transcript(args) => args.invoke(global_args),
        }
    }
}
