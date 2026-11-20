use facet::Facet;

#[derive(Facet, Debug)]
pub(super) struct InventoryManifestCwdFilter {
    pub(super) input: String,
    pub(super) normalized: String,
    pub(super) source: String,
}
