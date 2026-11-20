use super::ActiveThreadsReportLatestCommand;
use facet::Facet;

#[derive(Facet, Debug)]
pub struct ActiveThreadsReportThread {
    pub id: String,
    pub title: String,
    pub status: String,
    pub last_activity_ms: Option<i64>,
    pub observed_at_ms: i64,
    pub latest_command: Option<ActiveThreadsReportLatestCommand>,
    pub latest_turn_status: Option<String>,
    pub latest_command_availability: String,
}
