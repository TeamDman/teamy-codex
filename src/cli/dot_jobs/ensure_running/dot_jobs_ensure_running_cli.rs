use crate::cli::output::CliOutput;
use crate::dot_jobs::lifecycle;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;
use std::path::PathBuf;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotJobsEnsureRunningArgs {
    /// Canonical routing UUID. Defaults to the connection selected by config set.
    #[facet(args::named)]
    #[arbitrary(default)]
    connection: Option<String>,
    /// Alternate settings directory for isolated relay state.
    #[facet(args::named)]
    #[arbitrary(default)]
    config_dir: Option<PathBuf>,
}

impl DotJobsEnsureRunningArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        let explicit_root = self.config_dir.is_some();
        let root_dir = lifecycle::root_dir(self.config_dir)?;
        let id = lifecycle::connection_in(&root_dir, self.connection.as_deref())?;
        Ok(CliOutput::facet(
            lifecycle::ensure_running_in(&root_dir, explicit_root, id).await?,
            None,
        ))
    }
}
