use super::accepted_wake::AcceptedWake;
use crate::cli::output::CliOutput;
use crate::dot_jobs::lifecycle;
use arbitrary::Arbitrary;
use eyre::Context;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use figue as args;
use std::env;
use std::path::PathBuf;
use std::time::Duration;
use teamy_dot_bridge_protocol::WakeState;
use teamy_dot_bridge_protocol::managed;
use tokio::time::timeout;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotJobsTestWakeArgs {
    /// Canonical routing UUID. Defaults to the connection selected by config set.
    #[facet(args::named)]
    #[arbitrary(default)]
    connection: Option<String>,
    /// Alternate settings directory for isolated relay state.
    #[facet(args::named)]
    #[arbitrary(default)]
    config_dir: Option<PathBuf>,
}

impl DotJobsTestWakeArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        let root_dir = lifecycle::root_dir(self.config_dir)?;
        let id = lifecycle::connection_in(&root_dir, self.connection.as_deref())?;
        let paired = managed::probe_in(&root_dir, id, &env::current_exe()?)
            .await
            .map_err(|state| eyre!("connect the local relay first ({state:?})"))?;
        ensure!(
            matches!(
                paired.status.wake,
                WakeState::Ready | WakeState::AwaitingApproval | WakeState::PushReady
            ),
            "a verified event subscription is required (current wake state: {:?})",
            paired.status.wake
        );
        let job_id = timeout(
            Duration::from_secs(60),
            paired.client.test_wake(paired.pairing),
        )
        .await
        .wrap_err("timed out waiting for test wake outcome")?
        .map_err(|error| eyre!("test wake RPC failed: {error:?}"))?
        .ok_or_else(|| eyre!("no verified delivery receipt for this wake"))?;
        Ok(CliOutput::facet(AcceptedWake { job_id }, None))
    }
}
