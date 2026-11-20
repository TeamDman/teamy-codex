use facet::Facet;

#[derive(Facet, Debug, Clone, Default)]
pub struct UsageHistoryReportSource {
    pub path: String,
    pub bytes_at_open: u64,
    pub bytes_scanned: u64,
    pub lines_scanned: usize,
    pub cli_version: Option<String>,
    pub prefix_ordinal_exclusive: Option<u64>,
    pub prefix_truncated: bool,
    pub malformed_metadata_lines: usize,
    pub oversized_lines: usize,
    pub incomplete_trailing_lines: usize,
    pub response_records: usize,
    pub token_count_events: usize,
    pub repeated_counter_events: usize,
    pub counter_resets: usize,
    pub ambiguous_counter_changes: usize,
    pub inherited_records_excluded: usize,
    pub unknown_context_records: usize,
    pub compactions: usize,
    pub error: Option<String>,
}
