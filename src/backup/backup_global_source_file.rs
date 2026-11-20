use super::BackupFileSignature;
use std::path::PathBuf;

#[derive(Debug)]
pub(super) struct BackupGlobalSourceFile {
    pub(super) source: PathBuf,
    pub(super) relative: String,
    pub(super) signature: BackupFileSignature,
}
