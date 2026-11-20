use facet::Facet;

#[derive(Facet, Clone, Default)]
pub(crate) struct UsageHistoryContext {
    pub turn_id: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
}
