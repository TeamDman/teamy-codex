use facet::Facet;

#[derive(Clone, Facet, Debug, Eq, PartialEq)]
pub(super) struct BackupFileSignature {
    pub(super) size: u64,
    pub(super) modified_unix_ms: Option<i64>,
}
