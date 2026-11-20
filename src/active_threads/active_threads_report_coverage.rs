use facet::Facet;

#[derive(Facet, Debug)]
pub struct ActiveThreadsReportCoverage {
    pub source: String,
    pub connection: String,
    pub scope: String,
    pub complete: bool,
    pub observed_at_ms: i64,
    pub staleness: String,
    pub unknown_threads: usize,
    pub truncated: usize,
    pub issues: Vec<String>,
}

impl ActiveThreadsReportCoverage {
    pub(super) fn new(isolated: bool) -> Self {
        Self {
            source: if isolated {
                "isolated_app_server"
            } else {
                "shared_app_server_proxy"
            }
            .into(),
            connection: "connected".into(),
            scope: "selected runtime only; excludes other desktop/remote runtimes".into(),
            complete: !isolated,
            observed_at_ms: chrono::Utc::now().timestamp_millis(),
            staleness: "point-in-time snapshot; may change immediately".into(),
            unknown_threads: 0,
            truncated: 0,
            issues: if isolated {
                vec!["isolated server cannot observe desktop-owned work".into()]
            } else {
                vec![]
            },
        }
    }
}
