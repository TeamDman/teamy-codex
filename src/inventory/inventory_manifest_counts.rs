use facet::Facet;

#[derive(Facet, Debug)]
pub(super) struct InventoryManifestCounts {
    pub(super) matched: u64,
    pub(super) returned: u64,
    pub(super) truncated: u64,
}
