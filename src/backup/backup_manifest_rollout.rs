use super::BackupFileSignature;
use facet::Facet;

#[derive(Clone, Facet, Debug, Eq, PartialEq)]
pub(super) struct BackupManifestRollout {
    pub(super) signature: BackupFileSignature,
}
