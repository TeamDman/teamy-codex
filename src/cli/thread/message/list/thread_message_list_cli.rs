use crate::cli::global_args::GlobalArgs;
use crate::cli::output::CliOutput;
use crate::codex_state::list_thread_messages;
use crate::codex_state::resolve_codex_home;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;
use std::time::Duration;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct ThreadMessageListArgs {
    /// Codex thread identifier.
    #[facet(args::positional)]
    pub thread_id: String,

    /// Maximum number of messages to return. Defaults to 50.
    #[facet(args::named)]
    #[arbitrary(default)]
    pub limit: Option<usize>,
}

impl ThreadMessageListArgs {
    /// # Errors
    ///
    /// Returns an error when the thread database or rollout file cannot be read.
    pub fn invoke(self, global_args: &GlobalArgs) -> eyre::Result<CliOutput> {
        // Query/rollout read and rendering: setup plus 10 ms per requested row.
        let threshold = Some(
            Duration::from_secs(2).saturating_add(Duration::from_millis(
                u64::try_from(self.limit.unwrap_or(50))
                    .unwrap_or(u64::MAX)
                    .saturating_mul(10),
            )),
        );
        let codex_home = resolve_codex_home(global_args.codex_home.as_deref())?;
        let messages = list_thread_messages(&codex_home, &self)?;
        Ok(CliOutput::facet_rows(messages, threshold))
    }
}
