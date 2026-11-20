use facet::Facet;

#[derive(Clone, Facet, Debug)]
pub(super) struct InventoryManifestSqliteColumn {
    pub(super) ordinal: i64,
    pub(super) name: String,
    pub(super) declared_type: String,
    pub(super) not_null: bool,
    pub(super) primary_key: bool,
}
