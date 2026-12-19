//! Shared with the isolated Broker runner. Only non-secret routing metadata.

use eyre::Context;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

#[derive(Facet)]
pub(crate) struct WakeSettings {
    pub client: PathBuf,
    /// Legacy optional checksum field retained solely for backward compatibility with
    /// existing machine-local `wake.json` files.
    #[facet(default)]
    pub digest: Option<String>,
}

impl WakeSettings {
    pub(crate) fn new(client: PathBuf) -> Result<Self> {
        ensure!(
            client.is_absolute()
                && client
                    .file_name()
                    .is_some_and(|name| name.eq_ignore_ascii_case("tunnel-client.exe"))
                && client.is_file(),
            "select an existing absolute path to tunnel-client.exe"
        );
        Ok(Self {
            client,
            digest: None,
        })
    }

    pub(crate) fn load(directory: &Path) -> Result<Self> {
        let path = directory.join("wake.json");
        let bytes = fs::read(&path)
            .wrap_err_with(|| format!("could not read wake settings at {}", path.display()))?;
        let stored: Self = facet_json::from_slice(&bytes)
            .wrap_err_with(|| format!("invalid wake settings at {}", path.display()))?;
        Self::new(stored.client)
    }
}
