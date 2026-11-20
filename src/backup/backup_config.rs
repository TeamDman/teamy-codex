use eyre::ContextCompat;
use facet::Facet;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub(crate) struct BackupConfig {
    pub(super) destination: String,
}

impl BackupConfig {
    /// Locate the configuration file for the invoking user.
    ///
    /// # Errors
    /// Returns an error if the invoking user has no known config or home directory.
    pub fn locate() -> eyre::Result<PathBuf> {
        let config_root = dirs::config_dir()
            .or_else(dirs::home_dir)
            .context("could not determine a configuration directory")?;
        Ok(config_root.join("teamy-codex").join("backup.json"))
    }
}
