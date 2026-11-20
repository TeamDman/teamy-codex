use super::InventoryManifestCounts;
use super::InventoryManifestQuery;
use super::InventoryManifestRows;
use super::InventoryManifestSqlite;
use super::InventoryManifestTool;
use facet::Facet;

#[derive(Facet, Debug)]
pub(super) struct InventoryManifest {
    pub(super) format_version: u32,
    pub(super) kind: String,
    pub(super) generated_at: String,
    pub(super) generated_at_ms: i64,
    pub(super) query: InventoryManifestQuery,
    pub(super) sqlite: InventoryManifestSqlite,
    pub(super) counts: InventoryManifestCounts,
    pub(super) rows: InventoryManifestRows,
    pub(super) tool: InventoryManifestTool,
}
