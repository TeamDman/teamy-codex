use super::DotJobClient;
use super::JobId;
use super::JobStatus;
use eyre::bail;
use facet::Facet;

/// Look up one Dot job's state.
#[must_use = "Call execute to retrieve the Dot job status"]
#[derive(Clone, Debug, Facet)]
#[facet(traits(Clone))]
pub struct DotJobStatusRequest {
    pub id: JobId,
}

impl DotJobStatusRequest {
    /// # Errors
    ///
    /// Returns an error if the service rejects the read or returns an invalid response.
    pub async fn execute(self, client: &DotJobClient) -> eyre::Result<JobStatus> {
        let status: JobStatus = client.get(&[&self.id.to_string()]).await?;
        if status.id != self.id {
            bail!("Dot jobs status returned a different job ID");
        }
        Ok(status)
    }
}
