use super::InventoryManifestFile;
use super::InventoryManifestSqliteColumn;
use facet::Facet;

#[derive(Facet, Debug)]
pub(super) struct InventoryManifestSqlite {
    pub(super) open_mode: String,
    pub(super) sqlite_version: String,
    pub(super) journal_mode: String,
    pub(super) user_version: i64,
    pub(super) schema_version: i64,
    pub(super) data_version: i64,
    pub(super) database_file: InventoryManifestFile,
    pub(super) wal_file: InventoryManifestFile,
    pub(super) shm_file: InventoryManifestFile,
    pub(super) threads_schema_sql_sha256: String,
    pub(super) threads_columns: Vec<InventoryManifestSqliteColumn>,
}
