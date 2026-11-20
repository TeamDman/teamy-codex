use super::{WebhookDelivery, WebhookSubscription};
use chrono::Utc;
use eyre::{Result, bail, eyre};
use reqwest::{Client, Response, StatusCode, Url, redirect};
use serde_json::{Value, json};
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::time::Duration;
use subtle::ConstantTimeEq;
use tokio::net::lookup_host;
use tokio::time::{sleep, timeout};
use uuid::Uuid;

const MAX_EVENT_SIZE: usize = 256 * 1024;
const MAX_CHALLENGE_RESPONSE: usize = 4096;
const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(10);
const RETRY_DELAYS: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(2)];

/// Standard Webhooks over HTTPS with validated, pinned DNS resolution.
#[derive(Clone, Copy, Debug, Default)]
pub struct HttpsWebhookDelivery;

impl WebhookDelivery for HttpsWebhookDelivery {
    #[expect(
        clippy::disallowed_macros,
        clippy::disallowed_methods,
        reason = "The Standard Webhooks callback challenge and response are JSON wire objects"
    )]
    fn verify<'a>(
        &'a self,
        subscription: &'a WebhookSubscription,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let challenge = Uuid::new_v4().to_string();
            let event_id = format!("msg_verification_{}", Uuid::new_v4());
            let body = serde_json::to_vec(&json!({
                "type": "verification",
                "challenge": challenge,
            }))?;
            let result =
                timeout(ATTEMPT_TIMEOUT, async {
                    let mut response = Self::post(subscription, &event_id, &body).await?;
                    if !response.status().is_success() {
                        bail!("webhook verification rejected");
                    }
                    let mut received = Vec::new();
                    while let Some(chunk) = response.chunk().await.map_err(|_error| {
                        eyre!("webhook verification response could not be read")
                    })? {
                        if received.len() + chunk.len() > MAX_CHALLENGE_RESPONSE {
                            bail!("webhook verification response too large");
                        }
                        received.extend_from_slice(&chunk);
                    }
                    let response: Value = serde_json::from_slice(&received)
                        .map_err(|_error| eyre!("invalid webhook verification response"))?;
                    let echo = response["challenge"]
                        .as_str()
                        .ok_or_else(|| eyre!("missing webhook verification challenge"))?;
                    if !bool::from(challenge.as_bytes().ct_eq(echo.as_bytes())) {
                        bail!("webhook verification challenge did not match");
                    }
                    Ok(())
                })
                .await;
            result.map_err(|_error| eyre!("webhook verification timed out"))?
        })
    }

    fn deliver<'a>(
        &'a self,
        subscription: &'a WebhookSubscription,
        event_id: &'a str,
        body: &'a [u8],
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            if body.len() > MAX_EVENT_SIZE {
                bail!("MCP webhook event exceeds 256 KiB");
            }
            let mut delays = RETRY_DELAYS.into_iter();
            loop {
                let failure = match timeout(
                    ATTEMPT_TIMEOUT,
                    Self::post(subscription, event_id, body),
                )
                .await
                {
                    Ok(Ok(response)) => {
                        let status = response.status();
                        if status.is_success() {
                            return Ok(());
                        }
                        if !(status.is_server_error()
                            || status == StatusCode::TOO_MANY_REQUESTS
                            || status == StatusCode::REQUEST_TIMEOUT)
                        {
                            bail!("MCP webhook rejected with HTTP {status}");
                        }
                        eyre!("MCP webhook failed with HTTP {status}")
                    }
                    Ok(Err(error)) => error,
                    Err(_) => eyre!("MCP webhook timed out"),
                };
                let Some(delay) = delays.next() else {
                    return Err(failure);
                };
                sleep(delay).await;
            }
        })
    }
}

impl HttpsWebhookDelivery {
    async fn post(
        subscription: &WebhookSubscription,
        event_id: &str,
        body: &[u8],
    ) -> Result<Response> {
        let client = Self::pinned_client(&subscription.url).await?;
        let headers = subscription.signed_headers(event_id, Utc::now().timestamp(), body)?;
        client
            .post(subscription.url.clone())
            .headers(headers)
            .body(body.to_vec())
            .send()
            .await
            .map_err(|_error| eyre!("MCP webhook request failed"))
    }

    async fn pinned_client(url: &Url) -> Result<Client> {
        WebhookSubscription::validate_url(url)?;
        let host = url
            .host_str()
            .ok_or_else(|| eyre!("missing webhook callback hostname"))?;
        let port = url
            .port_or_known_default()
            .ok_or_else(|| eyre!("missing webhook callback port"))?;
        let literal = host.trim_start_matches('[').trim_end_matches(']');
        let mut client = Client::builder()
            .https_only(true)
            .redirect(redirect::Policy::none())
            .no_proxy()
            .retry(reqwest::retry::never());
        if let Ok(ip) = literal.parse::<IpAddr>() {
            if !Self::public_address(ip) {
                bail!("webhook destination address is not public");
            }
        } else {
            let addresses: Vec<SocketAddr> = lookup_host((host, port))
                .await
                .map_err(|_error| eyre!("webhook callback DNS lookup failed"))?
                .collect();
            if addresses.is_empty()
                || addresses
                    .iter()
                    .any(|addr| !Self::public_address(addr.ip()))
            {
                bail!("webhook destination addresses are not public");
            }
            // Pin this request's DNS results while preserving the original TLS hostname.
            client = client.resolve_to_addrs(host, &addresses);
        }
        client
            .build()
            .map_err(|_error| eyre!("could not build webhook HTTPS client"))
    }

    fn public_address(address: IpAddr) -> bool {
        match address.to_canonical() {
            IpAddr::V4(address) => !matches!(
                address.octets(),
                [0 | 10 | 127 | 224..=255, ..]
                    | [100, 64..=127, ..]
                    | [169, 254, ..]
                    | [172, 16..=31, ..]
                    | [192, 0, 0 | 2, _]
                    | [192, 88, 99, _]
                    | [192, 168, ..]
                    | [198, 18 | 19, ..]
                    | [198, 51, 100, _]
                    | [203, 0, 113, _]
            ),
            IpAddr::V6(address) => {
                matches!(address.segments()[0], 0x2000..=0x3fff)
                    && !matches!(
                        address.segments(),
                        [0x2001, 0..=0x1ff | 0x0db8, ..] | [0x2002, ..] | [0x3fff, 0..=0x0fff, ..]
                    )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::HttpsWebhookDelivery;

    #[test]
    fn blocks_nonpublic_ipv4_ipv6_and_mapped_addresses() {
        for address in [
            "127.0.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "192.0.2.1",
            "240.0.0.1",
            "::1",
            "::ffff:127.0.0.1",
            "2001:db8::1",
            "2002::1",
            "3fff::1",
            "fc00::1",
        ] {
            assert!(!HttpsWebhookDelivery::public_address(
                address.parse().unwrap()
            ));
        }
        for address in ["8.8.8.8", "2606:4700:4700::1111"] {
            assert!(HttpsWebhookDelivery::public_address(
                address.parse().unwrap()
            ));
        }
    }
}
