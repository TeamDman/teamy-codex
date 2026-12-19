use crate::cli::output::CliOutput;
use crate::dot_jobs::lifecycle;
use arbitrary::Arbitrary;
use eyre::eyre;
use facet::Facet;
use figue as args;
use std::path::PathBuf;
use teamy_dot_bridge_protocol::managed;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotJobsConfigCheckArgs {
    /// Alternate settings directory for offline configuration checks.
    #[facet(args::named)]
    #[arbitrary(default)]
    config_dir: Option<PathBuf>,
}

impl DotJobsConfigCheckArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        let installed = self.config_dir.is_none();
        let dir = lifecycle::root_dir(self.config_dir)?;
        let id =
            managed::read_selection(&dir)?.ok_or_else(|| eyre!("no selected Dot connection"))?;
        lifecycle::check_wake(&dir, id, installed)?;
        Ok(CliOutput::facet(
            lifecycle::status_in(&dir, id).await?,
            None,
        ))
    }
}
