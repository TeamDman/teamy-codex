use super::UsageCommand;
use crate::cli::global_args::GlobalArgs;
use crate::cli::output::CliOutput;
use crate::cli::output::OutputFormat;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;
use teamy_cancellation::CancellationScope;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct UsageArgs {
    #[facet(args::subcommand)]
    pub command: UsageCommand,
}

impl UsageArgs {
    /// # Errors
    /// Returns source, validation, serialization, or cancellation failures.
    pub fn invoke(
        self,
        global: &GlobalArgs,
        cancellation: &CancellationScope,
    ) -> eyre::Result<CliOutput> {
        if global.output_format == Some(OutputFormat::Csv) {
            eyre::bail!(
                "usage reports include scope/coverage and nested buckets; use --output-format json or text"
            );
        }
        match self.command {
            UsageCommand::History(args) => args.invoke(global, cancellation),
            UsageCommand::Snapshots(args) => args.invoke(global),
            UsageCommand::Records(args) => args.invoke(),
        }
    }
}
