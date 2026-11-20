use super::CliCommand;
use super::global_args::GlobalArgs;
use super::output::CliOutput;
use arbitrary::Arbitrary;
use eyre::Context;
use facet::Facet;
use figue as args;
use figue::FigueBuiltins;
use teamy_cancellation::CancellationScope;
use tokio::runtime::Builder as RuntimeBuilder;

#[derive(Facet, Arbitrary, Debug)]
pub struct Cli {
    #[facet(flatten)]
    pub global_args: GlobalArgs,

    #[facet(flatten)]
    #[arbitrary(default)]
    pub builtins: FigueBuiltins,

    #[facet(args::subcommand)]
    pub command: CliCommand,
}

impl Cli {
    /// # Errors
    ///
    /// Returns an error when the runtime cannot be built or command execution fails.
    pub fn invoke(self, cancellation: &CancellationScope) -> eyre::Result<CliOutput> {
        let runtime = RuntimeBuilder::new_multi_thread()
            .enable_all()
            .build()
            .wrap_err("failed to build tokio runtime")?;
        // Commands own cleanup of child processes and listeners after cancellation.
        runtime.block_on(cancellation.with_async_scope(|cancellation| async move {
            cancellation.bail_if_cancelled()?;
            self.command.invoke(&self.global_args, cancellation).await
        }))
    }
}
