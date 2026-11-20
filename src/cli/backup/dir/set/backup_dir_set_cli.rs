use crate::backup::directory_info;
use crate::backup::set_backup_directory;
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
        set_backup_directory(Path::new(&self.path))?;
        let source = resolve_codex_home(global_args.codex_home.as_deref())?;
        Ok(CliOutput::facet(
            directory_info(&source)?,
            Some(Duration::from_secs(1)),
        ))
    }
}
