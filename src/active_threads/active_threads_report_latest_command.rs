use facet::Facet;

#[derive(Facet, Debug)]
pub struct ActiveThreadsReportLatestCommand {
    pub id: String,
    pub display: String,
    pub status: Option<String>,
    pub started_at_ms: Option<i64>,
    pub arguments_redacted: bool,
}
