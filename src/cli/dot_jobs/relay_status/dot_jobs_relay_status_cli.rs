use crate::cli::output::CliOutput;
use crate::dot_jobs::lifecycle;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;
use std::path::PathBuf;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotJobsRelayStatusArgs {
    /// Canonical routing UUID. Defaults to the connection selected by config set.
    #[facet(args::named)]
    #[arbitrary(default)]
    connection: Option<String>,
    /// Alternate settings directory for isolated relay state.
    #[facet(args::named)]
    #[arbitrary(default)]
    config_dir: Option<PathBuf>,
}

impl DotJobsRelayStatusArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        let root_dir = lifecycle::root_dir(self.config_dir)?;
        let id = lifecycle::connection_in(&root_dir, self.connection.as_deref())?;
        Ok(CliOutput::facet(
            lifecycle::status_in(&root_dir, id).await?,
            None,
        ))
    }
}
