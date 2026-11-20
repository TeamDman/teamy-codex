use super::ChatgptTranscriptCommand;
use crate::cli::global_args::GlobalArgs;
use crate::cli::output::CliOutput;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct ChatgptTranscriptArgs {
    #[facet(args::subcommand)]
    pub command: ChatgptTranscriptCommand,
}

impl ChatgptTranscriptArgs {
    /// # Errors
    ///
    /// Returns an error if the selected offline operation fails.
    pub fn invoke(self, global_args: &GlobalArgs) -> eyre::Result<CliOutput> {
        match self.command {
            ChatgptTranscriptCommand::FromJson(args) => args.invoke(global_args),
        }
    }
}
