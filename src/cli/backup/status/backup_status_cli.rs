use crate::backup::BackupConfig;
use crate::backup::BackupDirectoryPath;
use crate::backup::status;
use crate::cli::global_args::GlobalArgs;
use crate::cli::output::CliOutput;
use crate::codex_state::resolve_codex_home;
use arbitrary::Arbitrary;
use facet::Facet;
use std::time::Duration;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct BackupStatusArgs {}

impl BackupStatusArgs {
    /// # Errors
    ///
    /// Returns an error when the Codex home or backup state cannot be read.
    pub fn invoke(global_args: &GlobalArgs) -> eyre::Result<CliOutput> {
        let source = resolve_codex_home(global_args.codex_home.as_deref())?;
        let config_path = BackupConfig::locate()?;
        let (destination, _) = BackupDirectoryPath::load(&config_path)?;
        let report = status(&source, &destination, &config_path)?;
        // Metadata inspection: setup plus 10 ms per source file/session.
        let items = report
            .source_sessions
            .saturating_add(report.source_global_files);
        let threshold = Some(Duration::from_secs(3).saturating_add(Duration::from_millis(
            u64::try_from(items).unwrap_or(u64::MAX).saturating_mul(10),
        )));
        Ok(CliOutput::facet(report, threshold))
    }
}
