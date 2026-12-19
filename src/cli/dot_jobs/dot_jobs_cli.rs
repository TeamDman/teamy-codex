use super::DotJobsCommand;
use crate::cli::output::CliOutput;
use crate::dot_jobs::DotJobClient;
use arbitrary::Arbitrary;
use eyre::eyre;
use facet::Facet;
use figue as args;
use std::env;
use std::time::Duration;
use teamy_cancellation::CancellationScope;

pub(super) const CALLER_TOKEN_ENV: &str = "TEAMY_DOT_JOBS_CALLER_TOKEN";
pub(super) const REQUEST_BUDGET: Option<Duration> = Some(Duration::from_secs(5));

/// Submit a job to a dedicated Dot MCP Events connector and retrieve its result.
#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotJobsArgs {
    #[facet(args::subcommand)]
    pub command: DotJobsCommand,
}

impl DotJobsArgs {
    /// # Errors
    ///
    /// Returns an error when the selected Dot jobs command fails or is cancelled.
    pub async fn invoke(self, cancellation: CancellationScope) -> eyre::Result<CliOutput> {
        match self.command {
            DotJobsCommand::Serve(args) => args.invoke(cancellation).await,
            DotJobsCommand::Daemon(args) => args.invoke(cancellation).await,
            DotJobsCommand::EnsureRunning(args) => {
                cancellation.cancellable_scope(|_| args.invoke()).await
            }
            DotJobsCommand::RelayStatus(args) => {
                cancellation.cancellable_scope(|_| args.invoke()).await
            }
            DotJobsCommand::Stop(args) => cancellation.cancellable_scope(|_| args.invoke()).await,
            DotJobsCommand::Config(args) => cancellation.cancellable_scope(|_| args.invoke()).await,
            DotJobsCommand::ApprovePush(args) => {
                cancellation.cancellable_scope(|_| args.invoke()).await
            }
            DotJobsCommand::Push(args) => args.invoke(cancellation).await,
            DotJobsCommand::TestWake(args) => {
                cancellation.cancellable_scope(|_| args.invoke()).await
            }
            command => {
                cancellation
                    .cancellable_scope(|_| invoke_client(command))
                    .await
            }
        }
    }
}

async fn invoke_client(command: DotJobsCommand) -> eyre::Result<CliOutput> {
    let endpoint = required_env("TEAMY_DOT_JOBS_URL")?;
    let bearer = required_env(CALLER_TOKEN_ENV)?;
    let client = DotJobClient::new(&endpoint, &bearer)?;
    match command {
        DotJobsCommand::Submit(args) => args.invoke(&client).await,
        DotJobsCommand::Status(args) => args.invoke(&client).await,
        DotJobsCommand::Result(args) => args.invoke(&client).await,
        _ => Err(eyre!("expected a Dot jobs client command")),
    }
}

#[expect(
    clippy::map_err_ignore,
    reason = "Invalid environment values can contain credentials"
)]
pub(super) fn required_env(name: &str) -> eyre::Result<String> {
    env::var(name).map_err(|_| eyre!("set {name} to a UTF-8 value"))
}
