use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

/// The persisted, machine-local Broker settings used by the Dot Gate 1 tunnel commands.
#[derive(Facet)]
#[facet(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Gate1BrokerConfig {
    pub(crate) account: String,
    pub(crate) runtime_key_ref: String,
    #[facet(default)]
    pub(crate) tunnel_id_ref: Option<String>,
}

impl fmt::Debug for Gate1BrokerConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Gate1BrokerConfig([redacted])")
    }
}

impl Gate1BrokerConfig {
    pub(crate) fn default_path() -> Result<PathBuf> {
        Ok(dirs::config_local_dir()
            .ok_or_else(|| eyre!("could not determine the local Gate 1 config directory"))?
            .join("teamy-codex")
            .join("dot-gate1.json"))
    }

    pub(crate) fn read(path: &Path) -> Result<Option<Self>> {
        Self::read_bytes(path)?
            .as_deref()
            .map(Self::parse)
            .transpose()
    }

    pub(crate) fn read_bytes(path: &Path) -> Result<Option<Vec<u8>>> {
        match fs::read(path) {
            Ok(contents) => Ok(Some(contents)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).wrap_err("could not read the Gate 1 config file"),
        }
    }

    pub(crate) fn parse(contents: &[u8]) -> Result<Self> {
        let config: Self = facet_json::from_slice(contents)
            .map_err(|_redacted| eyre!("invalid Gate 1 config file"))?;
        config.validate()?;
        Ok(config)
    }

    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            Self::valid_metadata(&self.account)
                && !self.account.trim().is_empty()
                && !self.account.starts_with('-'),
            "Gate 1 requires an explicit valid 1Password account"
        );
        Self::validate_reference(&self.runtime_key_ref)?;
        if let Some(reference) = &self.tunnel_id_ref {
            Self::validate_reference(reference)?;
            ensure!(
                reference != &self.runtime_key_ref,
                "Gate 1 tunnel ID and runtime key require distinct field references"
            );
        }
        Ok(())
    }

    fn valid_metadata(value: &str) -> bool {
        // Match the Broker's metadata limits without linking its Windows SDK into the CLI.
        !value.is_empty() && value.len() <= 1024 && !value.chars().any(char::is_control)
    }

    fn validate_reference(reference: &str) -> Result<()> {
        ensure!(
            Self::valid_metadata(reference)
                && reference.strip_prefix("op://").is_some_and(|path| {
                    let mut parts = path.split('/');
                    parts.clone().count() >= 3 && parts.all(|part| !part.trim().is_empty())
                }),
            "Gate 1 requires an exact 1Password item field reference"
        );
        Ok(())
    }
}
