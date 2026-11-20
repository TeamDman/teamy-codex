use crate::backup::BackupConfig;
use crate::backup::BackupDirectoryPath;
use crate::cli::global_args::GlobalArgs;
use crate::cli::output::CliOutput;
use crate::codex_state::resolve_codex_home;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;
use std::path::Path;
use std::time::Duration;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct BackupDirSetArgs {
    /// Directory that receives the incremental Codex backup.
    #[facet(args::positional)]
    pub path: String,
}

impl BackupDirSetArgs {
    /// # Errors
    ///
    /// Returns an error when the backup directory configuration cannot be
    /// persisted.
    pub fn invoke(self, global_args: &GlobalArgs) -> eyre::Result<CliOutput> {
        let destination = BackupDirectoryPath::resolve(Path::new(&self.path))?;
        let config_path = BackupConfig::locate()?;
        destination.save(&config_path)?;
        let source = resolve_codex_home(global_args.codex_home.as_deref())?;
        Ok(CliOutput::facet(
            destination.info(&source, &config_path, true),
            Some(Duration::from_secs(1)),
        ))
    }
}
