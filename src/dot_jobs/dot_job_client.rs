use eyre::bail;
use eyre::eyre;
use facet::Facet;
use reqwest::Client;
use reqwest::RequestBuilder;
use reqwest::Url;
use reqwest::header::AUTHORIZATION;
use reqwest::header::CONTENT_TYPE;
use reqwest::header::HeaderValue;
use reqwest::redirect::Policy;
use reqwest::retry;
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

    pub(super) async fn get<T: Facet<'static>>(&self, tail: &[&str]) -> eyre::Result<T> {
        let url = self.job_url(tail)?;
        self.send(self.http.get(url)).await
    }

    #[expect(
        clippy::map_err_ignore,
        reason = "Serialization diagnostics must omit the private request body"
    )]
    pub(super) async fn post<S: Facet<'static>, T: Facet<'static>>(
        &self,
        tail: &[&str],
        value: &S,
    ) -> eyre::Result<T> {
        let url = self.job_url(tail)?;
        let body = facet_json::to_string(value)
            .map_err(|_| eyre!("could not encode the Dot jobs request"))?;
        self.send(
            self.http
                .post(url)
                .header(CONTENT_TYPE, "application/json")
                .body(body),
        )
        .await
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
        clippy::map_err_ignore,
        reason = "Transport and JSON errors can carry URLs or reply data"
    )]
    async fn send<T: Facet<'static>>(&self, request: RequestBuilder) -> eyre::Result<T> {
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
        facet_json::from_slice(&body).map_err(|_| eyre!("Dot jobs returned invalid JSON"))
    }
}
