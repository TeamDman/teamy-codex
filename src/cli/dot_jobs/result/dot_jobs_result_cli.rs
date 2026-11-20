use super::super::dot_jobs_cli::REQUEST_BUDGET;
use crate::cli::output::CliOutput;
use crate::dot_jobs::DotJobClient;
use arbitrary::Arbitrary;
use facet::Facet;
use figue as args;

/// Retrieve the reply for a completed job.
#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct DotJobsResultArgs {
    /// Job ID returned by dot-jobs submit.
    #[facet(args::positional)]
    pub job_id: String,
}

impl DotJobsResultArgs {
    pub(in crate::cli::dot_jobs) async fn invoke(
        self,
        client: &DotJobClient,
    ) -> eyre::Result<CliOutput> {
        Ok(CliOutput::facet(
            client.result(self.job_id.parse()?).await?,
            REQUEST_BUDGET,
        ))
    }
}
