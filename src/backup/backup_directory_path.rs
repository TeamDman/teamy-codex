use super::BackupConfig;
use super::BackupDirectoryInfo;
use super::backup_file_io::write_json_atomic;
use super::backup_paths::display_path;
use eyre::Context;
use eyre::ContextCompat;
use eyre::bail;
use std::env::current_dir;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

/// An absolute destination for a Codex backup. It may not exist yet.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BackupDirectoryPath(PathBuf);

impl BackupDirectoryPath {
    const DEFAULT_LOCATION: &str = r"D:\OneDrive\Documents\Backups\codex\teamy-codex";

    /// Resolve a supplied destination without creating it.
    ///
    /// # Errors
    /// Returns an error for an empty path or if it cannot be made absolute.
    pub fn resolve(path: &Path) -> eyre::Result<Self> {
        if path.as_os_str().is_empty() {
            bail!("backup destination is empty");
        }
        let absolute = if path.is_absolute() {
            path.to_path_buf()
        } else {
            current_dir()?.join(path)
        };
        if !absolute.is_absolute() {
            bail!("backup destination could not be made absolute");
        }
        Ok(Self(absolute))
    }

    /// Load the destination and indicate whether it was explicitly configured.
    ///
    /// # Errors
    /// Returns an error if the saved configuration or destination is invalid.
    pub fn load(config_path: &Path) -> eyre::Result<(Self, bool)> {
        if !config_path.is_file() {
            return Ok((Self::resolve(Path::new(Self::DEFAULT_LOCATION))?, false));
        }
        let text = fs::read_to_string(config_path)
            .with_context(|| format!("failed to read {}", config_path.display()))?;
        let config: BackupConfig = facet_json::from_str(&text)
            .with_context(|| format!("failed to parse {}", config_path.display()))?;
        if config.destination.trim().is_empty() {
            bail!(
                "configured backup destination is empty in {}",
                config_path.display()
            );
        }
        Ok((Self::resolve(Path::new(&config.destination))?, true))
    }

    /// Persist this destination to the supplied configuration file.
    ///
    /// # Errors
    /// Returns an error if the configuration directory or file cannot be written.
    pub fn save(&self, config_path: &Path) -> eyre::Result<()> {
        let config_directory = config_path
            .parent()
            .context("backup configuration path has no parent directory")?;
        fs::create_dir_all(config_directory).with_context(|| {
            format!(
                "failed to create backup configuration directory {}",
                config_directory.display()
            )
        })?;
        write_json_atomic(
            config_path,
            &BackupConfig {
                destination: display_path(self.as_ref()),
            },
        )
    }

    #[must_use]
    pub fn info(&self, source: &Path, config_path: &Path, configured: bool) -> BackupDirectoryInfo {
        BackupDirectoryInfo {
            source: display_path(source),
            destination: display_path(self.as_ref()),
            config_path: display_path(config_path),
            configured,
        }
    }

    pub(super) fn validate_source(&self, source: &Path) -> eyre::Result<()> {
        let destination = self.as_ref();
        if source == destination || destination.starts_with(source) {
            bail!(
                "backup destination {} must not be the Codex home or one of its descendants {}",
                destination.display(),
                source.display()
            );
        }
        Ok(())
    }
}

impl AsRef<Path> for BackupDirectoryPath {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}
