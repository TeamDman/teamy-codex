use facet::Facet;

#[derive(Facet, Clone, Debug)]
pub(crate) struct UsageHistoryBase {
    pub thread_id: String,
    pub end_byte_offset: u64,
    pub end_ordinal_exclusive: u64,
}
