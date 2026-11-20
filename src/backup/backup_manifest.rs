use super::BackupManifestGlobalFile;
use super::BackupManifestSession;
use facet::Facet;
use std::collections::BTreeMap;

#[derive(Facet, Debug)]
pub(super) struct BackupManifest {
    pub(super) format_version: u32,
    pub(super) source: String,
    pub(super) completed_at: String,
    pub(super) sessions: BTreeMap<String, BackupManifestSession>,
    pub(super) global_files: BTreeMap<String, BackupManifestGlobalFile>,
}
