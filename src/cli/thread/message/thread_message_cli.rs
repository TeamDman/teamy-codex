use super::ThreadMessageCommand;
use crate::cli::global_args::GlobalArgs;
use crate::cli::output::CliOutput;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct ThreadMessageArgs {
    #[facet(args::subcommand)]
    pub command: ThreadMessageCommand,
}

impl ThreadMessageArgs {
    /// # Errors
    ///
    /// Returns an error when the selected message command cannot inspect Codex state.
    pub fn invoke(self, global_args: &GlobalArgs) -> eyre::Result<CliOutput> {
        match self.command {
            ThreadMessageCommand::List(args) => args.invoke(global_args),
        }
    }
}
