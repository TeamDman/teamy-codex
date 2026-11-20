use super::DotJobClient;
use super::JobPrompt;
use super::JobStatus;
use facet::Facet;

/// Submit a validated prompt to the dedicated Dot jobs queue.
#[must_use = "Call execute to submit the Dot job"]
#[derive(Clone, Debug, Facet)]
#[facet(traits(Clone))]
pub struct SubmitDotJobRequest {
    pub prompt: JobPrompt,
}

impl SubmitDotJobRequest {
    /// # Errors
    ///
    /// Returns an error if the service rejects the prompt or the response cannot be read.
    pub async fn execute(self, client: &DotJobClient) -> eyre::Result<JobStatus> {
        client.post(&[], &self).await
    }
}
