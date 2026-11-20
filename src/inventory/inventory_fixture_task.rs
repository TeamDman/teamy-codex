use std::path::Path;

#[derive(Debug)]
pub(super) struct InventoryFixtureTask<'a> {
    pub(super) id: &'a str,
    pub(super) cwd: &'a Path,
    pub(super) recency_at_ms: Option<i64>,
    pub(super) updated_at_ms: Option<i64>,
    pub(super) updated_at: Option<i64>,
    pub(super) archived: bool,
    pub(super) pinned: bool,
}
