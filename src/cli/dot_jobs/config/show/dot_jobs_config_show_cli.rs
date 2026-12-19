use crate::cli::output::CliOutput;
use crate::dot_jobs::lifecycle;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;
use std::path::PathBuf;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotJobsConfigShowArgs {
    /// Alternate settings directory for offline configuration checks.
    #[facet(args::named)]
    #[arbitrary(default)]
    config_dir: Option<PathBuf>,
}

impl DotJobsConfigShowArgs {
    pub(crate) fn invoke(self) -> eyre::Result<CliOutput> {
        let dir = lifecycle::root_dir(self.config_dir)?;
        Ok(CliOutput::facet(lifecycle::settings(&dir)?, None))
    }
}
