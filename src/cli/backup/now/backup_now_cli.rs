use crate::backup::BackupConfig;
use crate::backup::BackupDirectoryPath;
use crate::backup::default_backup_jobs;
use crate::backup::run_backup;
use crate::cli::global_args::GlobalArgs;
use crate::cli::output::CliOutput;
use crate::codex_state::resolve_codex_home;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;
use teamy_cancellation::CancellationScope;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct BackupNowArgs {
    /// Concurrent session copies; defaults to min(4, available parallelism).
    #[facet(args::named)]
    #[arbitrary(default)]
    pub jobs: Option<usize>,
}

impl BackupNowArgs {
    /// # Errors
    ///
    /// Returns an error when the Codex home cannot be read or the backup
    /// destination cannot be updated.
    pub fn invoke(
        self,
        global_args: &GlobalArgs,
        cancellation: &CancellationScope,
    ) -> eyre::Result<CliOutput> {
        let source = resolve_codex_home(global_args.codex_home.as_deref())?;
        let config_path = BackupConfig::locate()?;
        let (destination, _) = BackupDirectoryPath::load(&config_path)?;
        let report = run_backup(
            &source,
            &destination,
            cancellation,
            self.jobs.unwrap_or_else(default_backup_jobs),
        )?;
        // Local archival has no byte limit and may traverse arbitrary attachment trees.
        // Keep its existing copy-rate and ETA tracing separate from completion budgets.
        Ok(CliOutput::facet(report, None))
    }
}
