use chrono::DateTime;
use chrono::Utc;

pub(crate) struct UsageTimeBounds {
    pub since: Option<DateTime<Utc>>,
    pub until: Option<DateTime<Utc>>,
}
