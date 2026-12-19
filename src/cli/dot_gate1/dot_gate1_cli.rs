use super::DotGate1Command;
use crate::cli::output::CliOutput;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;
use teamy_cancellation::CancellationScope;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotGate1Args {
    #[facet(args::subcommand)]
    pub command: DotGate1Command,
}

impl DotGate1Args {
    /// # Errors
    /// Returns an error when the requested Gate 1 operation fails or is cancelled.
    pub async fn invoke(self, cancellation: CancellationScope) -> eyre::Result<CliOutput> {
        match self.command {
            DotGate1Command::Config(args) => {
                cancellation.bail_if_cancelled()?;
                args.invoke()
            }
            #[cfg(all(windows, feature = "dot-gate1"))]
            DotGate1Command::Run(args) => args.invoke(cancellation).await,
            #[cfg(all(windows, feature = "dot-jobs"))]
            DotGate1Command::Wake(args) => args.invoke(cancellation).await,
        }
    }
}
