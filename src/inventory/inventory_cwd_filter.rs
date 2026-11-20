use std::path::PathBuf;

#[derive(Debug)]
pub(super) struct InventoryCwdFilter {
    pub(super) input: String,
    pub(super) normalized: String,
    pub(super) path: PathBuf,
}
