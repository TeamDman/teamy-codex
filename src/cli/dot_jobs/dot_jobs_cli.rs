use super::result::DotJobsResultArgs;
use super::serve::DotJobsServeArgs;
use super::status::DotJobsStatusArgs;
use super::submit::DotJobsSubmitArgs;
use crate::cli::output::CliOutput;
use crate::dot_jobs::DotJobClient;
use arbitrary::Arbitrary;
use eyre::eyre;
use facet::Facet;
use figue as args;
use std::time::Duration;
use teamy_cancellation::CancellationToken;

pub(super) const CALLER_TOKEN_ENV: &str = "TEAMY_DOT_JOBS_CALLER_TOKEN";
pub(super) const REQUEST_BUDGET: Option<Duration> = Some(Duration::from_secs(5));

/// Submit a job to a dedicated Dot MCP Events connector and retrieve its result.
#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotJobsArgs {
    #[facet(args::subcommand)]
    pub command: DotJobsCommand,
}

#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum DotJobsCommand {
    Serve(DotJobsServeArgs),
    Submit(DotJobsSubmitArgs),
    Status(DotJobsStatusArgs),
    Result(DotJobsResultArgs),
}

impl DotJobsArgs {
    /// # Errors
    ///
    /// Returns an error when the selected Dot jobs command fails or is cancelled.
    pub async fn invoke(self, cancellation: CancellationToken) -> eyre::Result<CliOutput> {
        cancellation.bail_if_cancelled()?;
        match self.command {
            DotJobsCommand::Serve(args) => args.invoke(cancellation).await,
            command => tokio::select! {
                biased;
                () = wait_for_cancellation(&cancellation) => {
                    cancellation.bail_if_cancelled()?;
                    Err(eyre!("Dot jobs command cancelled"))
                }
                result = invoke_client(command) => result,
            },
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
        DotJobsCommand::Serve(_) => Err(eyre!("expected a Dot jobs client command")),
    }
}

#[expect(
    clippy::map_err_ignore,
    reason = "Invalid environment values can contain credentials"
)]
pub(super) fn required_env(name: &str) -> eyre::Result<String> {
    std::env::var(name).map_err(|_| eyre!("set {name} to a UTF-8 value"))
}

pub(super) async fn wait_for_cancellation(cancellation: &CancellationToken) {
    while !cancellation.is_cancelled() {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
