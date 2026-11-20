//! Read-only usage queries. Snapshot counters never imply historical attribution.
pub mod history;
pub mod records;
pub mod snapshots;
mod usage_group;
mod usage_query;
mod usage_time_bounds;

use chrono::DateTime;
use chrono::Utc;
use eyre::Context;
pub use usage_group::UsageGroup;
pub use usage_query::UsageQuery;

pub(crate) fn parse_time(value: &str) -> eyre::Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .map(|time| time.with_timezone(&Utc))
        .wrap_err_with(|| format!("invalid RFC3339 timestamp with explicit UTC offset: {value}"))
}

pub(crate) fn observed_at() -> String {
    Utc::now().to_rfc3339()
}
