use std::path::PathBuf;

#[derive(Debug)]
pub struct InventoryRequest {
    pub active_since: String,
    pub cwd_under: Vec<String>,
    pub include_archived: bool,
    pub limit: Option<usize>,
    pub manifest_path: PathBuf,
    pub overwrite_manifest: bool,
}
