use super::DotJobClient;
use super::JobId;
use super::JobResult;
use eyre::bail;
use facet::Facet;

/// Retrieve one Dot job's completed reply.
#[must_use = "Call execute to retrieve the Dot job result"]
#[derive(Clone, Debug, Facet)]
#[facet(traits(Clone))]
pub struct DotJobResultRequest {
    pub id: JobId,
}

impl DotJobResultRequest {
    /// # Errors
    ///
    /// Returns an error if the reply is unavailable or the response cannot be read.
    pub async fn execute(self, client: &DotJobClient) -> eyre::Result<JobResult> {
        let result: JobResult = client.get(&[&self.id.to_string(), "result"]).await?;
        if result.id != self.id {
            bail!("Dot jobs result returned a different job ID");
        }
        Ok(result)
    }
}
