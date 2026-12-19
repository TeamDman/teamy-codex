use crate::cli::output::CliOutput;
use crate::dot_jobs::lifecycle;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;
use std::path::PathBuf;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotJobsConfigSetArgs {
    /// Alternate settings directory for offline configuration checks.
    #[facet(args::named)]
    #[arbitrary(default)]
    config_dir: Option<PathBuf>,
    /// Explicit canonical connection UUID. Omit to retain or generate the selection.
    #[facet(args::named, sensitive)]
    #[arbitrary(default)]
    connection: Option<String>,
    /// Absolute path to the official tunnel-client.exe for synthetic wakes or voice push.
    #[facet(args::named, sensitive)]
    #[arbitrary(default)]
    wake_client: Option<PathBuf>,
    /// Remove the wake configuration. No transcript authorization is changed.
    #[facet(args::named)]
    #[arbitrary(default)]
    disable_wake: bool,
    /// Use a dedicated push-only event subscription. Requires a private receipt before arming.
    #[facet(args::named)]
    #[arbitrary(default)]
    inline_push: bool,
}

impl DotJobsConfigSetArgs {
    pub(crate) fn invoke(self) -> eyre::Result<CliOutput> {
        let dir = lifecycle::root_dir(self.config_dir)?;
        Ok(CliOutput::facet(
            lifecycle::configure(
                &dir,
                self.connection.as_deref(),
                false,
                self.wake_client,
                self.disable_wake,
                self.inline_push,
            )?,
            None,
        ))
    }
}
