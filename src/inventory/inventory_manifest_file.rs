use facet::Facet;

#[derive(Facet, Debug)]
pub(super) struct InventoryManifestFile {
    pub(super) path: String,
    pub(super) exists: bool,
    pub(super) size_bytes: Option<u64>,
    pub(super) modified_unix_ms: Option<i64>,
}
