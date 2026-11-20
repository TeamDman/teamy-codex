use facet::Facet;

#[derive(Facet, Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct UsageReportBucketKey {
    pub thread_id: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub day_utc: Option<String>,
}
