use super::ActiveThreadsReportCoverage;
use super::ActiveThreadsReportThread;
use facet::Facet;

#[derive(Facet, Debug)]
pub struct ActiveThreadsReport {
    pub data: Vec<ActiveThreadsReportThread>,
    pub coverage: ActiveThreadsReportCoverage,
}

impl ActiveThreadsReport {
    #[must_use]
    pub fn disconnected(isolated: bool) -> Self {
        let mut coverage = ActiveThreadsReportCoverage::new(isolated);
        coverage.connection = "disconnected".into();
        coverage.complete = false;
        coverage.issues.push(
            "selected app-server unavailable or request failed; no activity conclusion possible"
                .into(),
        );
        Self {
            data: vec![],
            coverage,
        }
    }
}
