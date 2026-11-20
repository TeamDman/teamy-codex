use crate::backup::BackupConfig;
use crate::backup::BackupDirectoryPath;
use crate::cli::global_args::GlobalArgs;
use crate::cli::output::CliOutput;
use crate::codex_state::resolve_codex_home;
use arbitrary::Arbitrary;
use facet::Facet;
use std::time::Duration;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct BackupDirShowArgs {}

impl BackupDirShowArgs {
    /// # Errors
    ///
    /// Returns an error when the Codex home or backup configuration cannot be
    /// resolved.
    pub fn invoke(global_args: &GlobalArgs) -> eyre::Result<CliOutput> {
        let source = resolve_codex_home(global_args.codex_home.as_deref())?;
        let config_path = BackupConfig::locate()?;
        let (destination, configured) = BackupDirectoryPath::load(&config_path)?;
        Ok(CliOutput::facet(
            destination.info(&source, &config_path, configured),
            Some(Duration::from_secs(1)),
        ))
    }
}
