use super::BackupFileSignature;
use facet::Facet;

#[derive(Clone, Facet, Debug)]
pub(super) struct BackupManifestGlobalFile {
    pub(super) present: bool,
    pub(super) signature: BackupFileSignature,
}
