use super::UsageReportBucketKey;
use super::UsageTokens;
use facet::Facet;

#[derive(Facet, Debug, Clone, PartialEq, Eq)]
pub struct UsageReportBucket {
    pub key: UsageReportBucketKey,
    pub responses: usize,
    pub tokens: UsageTokens,
}
