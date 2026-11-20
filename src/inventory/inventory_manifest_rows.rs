use facet::Facet;

#[derive(Facet, Debug)]
pub(super) struct InventoryManifestRows {
    pub(super) canonicalization: String,
    pub(super) sha256: String,
}
