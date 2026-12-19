use super::result::DotJobsResultArgs;
use super::serve::DotJobsServeArgs;
use super::status::DotJobsStatusArgs;
use super::submit::DotJobsSubmitArgs;
use arbitrary::Arbitrary;
use facet::Facet;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum DotJobsCommand {
    /// Run a dedicated per-connection, local-only excerpt relay.
    Daemon(super::daemon::DotJobsDaemonArgs),
    /// Start or reuse the selected local relay and wait for verified pairing.
    EnsureRunning(super::ensure_running::DotJobsEnsureRunningArgs),
    /// Inspect the local relay without starting it.
    RelayStatus(super::relay_status::DotJobsRelayStatusArgs),
    /// Stop only the authenticated owner of this connection.
    Stop(super::stop::DotJobsStopArgs),
    /// Manage the per-user routing selection shared with Transcriber.
    Config(super::config::DotJobsConfigArgs),
    /// Pin the recipient of the latest synthetic delivery check using its marker on stdin.
    ApprovePush(super::approve_push::DotJobsApprovePushArgs),
    /// Push text directly to the verified private Dot chat through the running local relay.
    Push(super::push::DotJobsPushArgs),
    /// Emit one generated test message. No input is accepted.
    TestWake(super::test_wake::DotJobsTestWakeArgs),
    Serve(DotJobsServeArgs),
    Submit(DotJobsSubmitArgs),
    Status(DotJobsStatusArgs),
    Result(DotJobsResultArgs),
}
