use super::{JobId, JobResult, JobStatus, MAX_JOB_TEXT_BYTES};
use eyre::{bail, eyre};
use reqwest::header::{AUTHORIZATION, HeaderValue};
use reqwest::redirect::Policy;
use reqwest::retry;
use reqwest::{Client, RequestBuilder, Url};
use serde::de::DeserializeOwned;
use std::fmt;
use std::net::IpAddr;
use std::time::Duration;

const MAX_RESPONSE_BYTES: usize = 256 * 1024;

/// Authenticated client for the submitter's Dot jobs HTTP API.
#[derive(Clone)]
pub struct DotJobClient {
    endpoint: Url,
    bearer: HeaderValue,
    http: Client,
}

impl fmt::Debug for DotJobClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DotJobClient").finish_non_exhaustive()
    }
}

impl DotJobClient {
    /// Use the service base URL and the caller credential.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid URL, an unsupported transport, an
    /// invalid bearer credential, or a failure to configure the HTTP client.
    #[expect(
        clippy::map_err_ignore,
        reason = "The URL and credential cannot appear in configuration diagnostics"
    )]
    pub fn new(endpoint: &str, bearer: &str) -> eyre::Result<Self> {
        let endpoint = Url::parse(endpoint).map_err(|_| eyre!("invalid Dot jobs base URL"))?;
        if endpoint.host_str().is_none()
            || endpoint.cannot_be_a_base()
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
            || endpoint.query().is_some()
            || endpoint.fragment().is_some()
        {
            bail!("Dot jobs base URL must have a host and no credentials, query, or fragment");
        }
        let numeric_loopback = endpoint.host_str().is_some_and(|host| {
            host.trim_matches(['[', ']'])
                .parse::<IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
        });
        if endpoint.scheme() != "https" && !(endpoint.scheme() == "http" && numeric_loopback) {
            bail!("Dot jobs requires HTTPS or a numeric loopback HTTP address");
        }

        if bearer.is_empty() || !bearer.bytes().all(|byte| byte.is_ascii_graphic()) {
            bail!("invalid Dot jobs caller credential");
        }
        let mut bearer = HeaderValue::from_str(&format!("Bearer {bearer}"))
            .map_err(|_| eyre!("invalid Dot jobs caller credential"))?;
        bearer.set_sensitive(true);

        let http = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .retry(retry::never())
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|_| eyre!("failed to initialize the Dot jobs HTTP client"))?;
        Ok(Self {
            endpoint,
            bearer,
            http,
        })
    }

    /// Submit a job and return its initial status.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid prompt text or if the service cannot be
    /// reached, rejects the request, or returns an invalid response.
    pub async fn submit(&self, prompt: &str) -> eyre::Result<JobStatus> {
        #[derive(serde::Serialize)]
        struct SubmitBody<'a> {
            prompt: &'a str,
        }

        if prompt.trim().is_empty() || prompt.len() > MAX_JOB_TEXT_BYTES {
            bail!("Dot job prompt must contain text and be at most {MAX_JOB_TEXT_BYTES} bytes");
        }
        let url = self.job_url(&[])?;
        self.send(self.http.post(url).json(&SubmitBody { prompt }))
            .await
    }

    /// Get the current status of a job.
    ///
    /// # Errors
    ///
    /// Returns an error if the service cannot be reached, rejects the request,
    /// or returns an invalid response.
    pub async fn status(&self, id: JobId) -> eyre::Result<JobStatus> {
        let url = self.job_url(&[&id.to_string()])?;
        let status: JobStatus = self.send(self.http.get(url)).await?;
        if status.id != id {
            bail!("Dot jobs status returned a different job ID");
        }
        Ok(status)
    }

    /// Get a completed job's reply.
    ///
    /// # Errors
    ///
    /// Returns an error if the job has no result, the service cannot be
    /// reached, the request is rejected, or the response is invalid.
    pub async fn result(&self, id: JobId) -> eyre::Result<JobResult> {
        let url = self.job_url(&[&id.to_string(), "result"])?;
        let result: JobResult = self.send(self.http.get(url)).await?;
        if result.id != id {
            bail!("Dot jobs result returned a different job ID");
        }
        Ok(result)
    }

    fn job_url(&self, tail: &[&str]) -> eyre::Result<Url> {
        let mut url = self.endpoint.clone();
        url.path_segments_mut()
            .map_err(|()| eyre!("invalid Dot jobs base URL"))?
            .pop_if_empty()
            .push("jobs")
            .extend(tail);
        Ok(url)
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Deserialize bounded responses from the Dot jobs Serde wire API"
    )]
    #[expect(
        clippy::map_err_ignore,
        reason = "Transport and JSON errors can carry URLs or reply data"
    )]
    async fn send<T: DeserializeOwned>(&self, request: RequestBuilder) -> eyre::Result<T> {
        let mut response = request
            .header(AUTHORIZATION, self.bearer.clone())
            .send()
            .await
            .map_err(|_| eyre!("Dot jobs request failed"))?;
        if !response.status().is_success() {
            bail!(
                "Dot jobs service rejected the request (HTTP {})",
                response.status().as_u16()
            );
        }

        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| eyre!("Dot jobs response could not be read"))?
        {
            if chunk.len() > MAX_RESPONSE_BYTES - body.len() {
                bail!("Dot jobs response exceeded {MAX_RESPONSE_BYTES} bytes");
            }
            body.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&body).map_err(|_| eyre!("Dot jobs returned invalid JSON"))
    }
}
