use crate::cli::output::CliOutput;
use crate::dot_jobs::lifecycle;
use arbitrary::Arbitrary;
use eyre::Context;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use figue as args;
use std::env;
use std::io;
use std::path::PathBuf;
use std::time::Duration;
use teamy_dot_bridge_protocol::managed;
use tokio::task;
use tokio::time::timeout;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotJobsApprovePushArgs {
    /// Canonical routing UUID. Defaults to the connection selected by config set.
    #[facet(args::named)]
    #[arbitrary(default)]
    connection: Option<String>,
    /// Alternate settings directory for isolated relay state.
    #[facet(args::named)]
    #[arbitrary(default)]
    config_dir: Option<PathBuf>,
}

impl DotJobsApprovePushArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        let root_dir = lifecycle::root_dir(self.config_dir)?;
        let id = lifecycle::connection_in(&root_dir, self.connection.as_deref())?;
        let input = task::spawn_blocking(|| {
            let mut line = String::new();
            io::stdin().read_line(&mut line)?;
            Ok::<_, io::Error>(line)
        })
        .await
        .wrap_err("stdin reader task panicked")?
        .wrap_err("could not read confirmation marker from stdin")?;
        let marker = managed::parse_id(input.trim())?;
        let paired = managed::probe_in(&root_dir, id, &env::current_exe()?)
            .await
            .map_err(|state| eyre!("connect the local relay first ({state:?})"))?;
        let ok = timeout(
            Duration::from_secs(4),
            paired
                .client
                .approve_push(paired.pairing, marker.to_string()),
        )
        .await
        .wrap_err("timed out confirming recipient with Dot relay")?
        .map_err(|error| eyre!("recipient confirmation RPC failed: {error:?}"))?;
        ensure!(ok, "missing, expired or mismatched private receipt");
        Ok(CliOutput::facet(
            lifecycle::status_in(&root_dir, id).await?,
            None,
        ))
    }
}
