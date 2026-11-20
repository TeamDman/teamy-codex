use super::BackupFileSignature;
use super::BackupManifestRollout;
use std::path::PathBuf;

#[derive(Debug)]
pub(super) struct BackupSessionWork {
    pub(super) session_id: String,
    pub(super) archived: bool,
    pub(super) metadata_path: PathBuf,
    pub(super) metadata_bytes: Vec<u8>,
    pub(super) metadata_changed: bool,
    pub(super) rollout_source: Option<PathBuf>,
    pub(super) rollout_destination: PathBuf,
    pub(super) rollout_signature: Option<BackupFileSignature>,
    pub(super) rollout_needs_copy: bool,
}

impl BackupSessionWork {
    pub(super) fn needs_write(&self) -> bool {
        self.metadata_changed || self.rollout_needs_copy
    }

    pub(super) fn planned_bytes(&self) -> u64 {
        let metadata_bytes = self
            .metadata_changed
            .then_some(self.metadata_bytes.len())
            .map_or(0, |bytes| u64::try_from(bytes).unwrap_or(u64::MAX));
        let rollout_bytes = if self.rollout_needs_copy {
            self.rollout_signature
                .as_ref()
                .map_or(0, |value| value.size)
        } else {
            0
        };
        metadata_bytes.saturating_add(rollout_bytes)
    }

    pub(super) fn rollout_record(&self) -> Option<BackupManifestRollout> {
        self.rollout_signature
            .clone()
            .map(|signature| BackupManifestRollout { signature })
    }
}
