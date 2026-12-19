use super::app_server::AppServerArgs;
use super::backup::BackupArgs;
use super::chatgpt::ChatgptArgs;
use super::dashboard::DashboardArgs;
use super::dot_gate1::DotGate1Args;
#[cfg(feature = "dot-jobs")]
use super::dot_jobs::DotJobsArgs;
use super::global_args::GlobalArgs;
use super::output::CliOutput;
#[cfg(feature = "telemetry")]
use super::telemetry::TelemetryArgs;
use super::thread::ThreadArgs;
use super::usage::UsageArgs;
use arbitrary::Arbitrary;
use facet::Facet;
use teamy_cancellation::CancellationScope;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum CliCommand {
    AppServer(AppServerArgs),
    Backup(BackupArgs),
    Chatgpt(ChatgptArgs),
    Thread(ThreadArgs),
    Usage(UsageArgs),
    #[cfg(feature = "telemetry")]
    Telemetry(TelemetryArgs),
    Dashboard(DashboardArgs),
    /// Manage settings for the Dot Gate 1 test runner.
    DotGate1(DotGate1Args),
    #[cfg(feature = "dot-jobs")]
    DotJobs(DotJobsArgs),
}

impl CliCommand {
    /// # Errors
    ///
    /// Returns an error when the selected command cannot inspect Codex state or is cancelled.
    pub async fn invoke(
        self,
        global_args: &GlobalArgs,
        cancellation: CancellationScope,
    ) -> eyre::Result<CliOutput> {
        match self {
            Self::AppServer(args) => args.invoke(global_args, cancellation).await,
            Self::Backup(args) => args.invoke(global_args, &cancellation),
            Self::Chatgpt(args) => args.invoke(global_args),
            Self::Thread(args) => args.invoke(global_args, cancellation).await,
            Self::Usage(args) => args.invoke(global_args, &cancellation),
            #[cfg(feature = "telemetry")]
            Self::Telemetry(args) => args.invoke(cancellation).await,
            Self::Dashboard(args) => args.invoke(global_args, cancellation).await,
            Self::DotGate1(args) => args.invoke(cancellation).await,
            #[cfg(feature = "dot-jobs")]
            Self::DotJobs(args) => args.invoke(cancellation).await,
        }
    }
}
