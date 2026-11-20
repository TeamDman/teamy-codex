use super::InventoryManifestFile;
use facet::Facet;

#[derive(Facet, Debug)]
pub(super) struct InventoryManifestTool {
    pub(super) package_name: String,
    pub(super) package_version: String,
    pub(super) repository_url: String,
    pub(super) repository_root: String,
    pub(super) revision: String,
    pub(super) branch: String,
    pub(super) worktree_status: String,
    pub(super) build_timestamp_unix: String,
    pub(super) build_target: String,
    pub(super) build_profile: String,
    pub(super) rustc_version: String,
    pub(super) executable: InventoryManifestFile,
}
