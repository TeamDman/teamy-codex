use super::UsageGroup;
use super::parse_time;
use super::usage_time_bounds::UsageTimeBounds;
use arbitrary::Arbitrary;
use eyre::bail;
use facet::Facet;

/// Filters apply to individual completed responses before aggregation.
/// Times are RFC3339 with explicit offsets, inclusive since and exclusive until.
#[derive(Facet, Arbitrary, Debug, Clone, Default, PartialEq, Eq)]
pub struct UsageQuery {
    pub threads: Vec<String>,
    pub models: Vec<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    pub group_by: Vec<UsageGroup>,
}

impl UsageQuery {
    pub(crate) fn bounds(&self) -> eyre::Result<UsageTimeBounds> {
        let since = self.since.as_deref().map(parse_time).transpose()?;
        let until = self.until.as_deref().map(parse_time).transpose()?;
        if let (Some(start), Some(end)) = (since, until)
            && start >= end
        {
            bail!("--since must precede --until (half-open interval)");
        }
        if self
            .threads
            .iter()
            .chain(&self.models)
            .any(|s| s.trim().is_empty())
        {
            bail!("thread/model filters cannot be empty");
        }
        let mut groups = self.group_by.clone();
        groups.sort();
        groups.dedup();
        if groups.len() != self.group_by.len() {
            bail!("duplicate group-by dimension");
        }
        Ok(UsageTimeBounds { since, until })
    }
}
