use super::BackupManifestGlobalFile;
use super::BackupManifestSession;
use eyre::Context;
use eyre::bail;
use facet::Facet;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub(super) const BACKUP_MANIFEST_FILE: &str = ".teamy-codex-backup.json";
pub(super) const BACKUP_MANIFEST_VERSION: u32 = 2;

#[derive(Facet, Debug)]
pub(super) struct BackupManifest {
    pub(super) format_version: u32,
    pub(super) source: String,
    pub(super) completed_at: String,
    pub(super) sessions: BTreeMap<String, BackupManifestSession>,
    pub(super) global_files: BTreeMap<String, BackupManifestGlobalFile>,
}

impl BackupManifest {
    pub(super) fn load(path: &Path) -> eyre::Result<Option<Self>> {
        if !path.is_file() {
            return Ok(None);
        }
        let text = fs::read_to_string(path)
            .with_context(|| format!("failed to read {}", path.display()))?;
        let manifest: Self = facet_json::from_str(&text)
            .with_context(|| format!("failed to parse {}", path.display()))?;
        if manifest.format_version != BACKUP_MANIFEST_VERSION {
            bail!(
                "unsupported backup manifest version {} in {}",
                manifest.format_version,
                path.display()
            );
        }
        Ok(Some(manifest))
    }
}
