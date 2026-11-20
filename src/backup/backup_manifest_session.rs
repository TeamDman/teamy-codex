use super::BackupManifestRollout;
use facet::Facet;

#[derive(Clone, Facet, Debug)]
pub(super) struct BackupManifestSession {
    pub(super) present: bool,
    pub(super) archived: bool,
    pub(super) rollout: Option<BackupManifestRollout>,
}
