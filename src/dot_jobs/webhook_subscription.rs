use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use eyre::Result;
use eyre::bail;
use eyre::eyre;
use hmac::Hmac;
use hmac::Mac;
use reqwest::Url;
use reqwest::header::CONTENT_TYPE;
use reqwest::header::HeaderMap;
use reqwest::header::HeaderValue;
use sha2::Sha256;
use std::fmt::Debug;
use std::fmt::Formatter;
use std::fmt::{self};

/// A verified destination's identity, address, and Standard Webhooks key.
#[derive(Clone)]
pub struct WebhookSubscription {
    pub id: String,
    pub url: Url,
    secret: Vec<u8>,
    previous: Option<(Vec<u8>, i64)>,
}

impl Debug for WebhookSubscription {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebhookSubscription")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl WebhookSubscription {
    /// Validate the callback URL and decode a Standard Webhooks signing secret.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid URL, subscription ID, or secret.
    pub fn new(id: String, url: Url, secret: &str) -> Result<Self> {
        Self::validate_url(&url)?;
        if id.is_empty() || HeaderValue::from_str(&id).is_err() {
            bail!("invalid webhook subscription identifier");
        }
        Ok(Self {
            id,
            url,
            secret: Self::decode_secret(secret)?,
            previous: None,
        })
    }

    pub(super) fn validate_url(url: &Url) -> Result<()> {
        if url.scheme() != "https"
            || !url.has_host()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
        {
            bail!("webhook callback must be HTTPS without credentials or a fragment");
        }
        Ok(())
    }

    fn decode_secret(secret: &str) -> Result<Vec<u8>> {
        let encoded = secret
            .strip_prefix("whsec_")
            .ok_or_else(|| eyre!("invalid webhook signing secret"))?;
        let secret = STANDARD
            .decode(encoded)
            .map_err(|_error| eyre!("invalid webhook signing secret"))?;
        if !(24..=64).contains(&secret.len()) {
            bail!("invalid webhook signing secret length");
        }
        Ok(secret)
    }

    pub(super) fn encoded_secret(&self) -> String {
        format!("whsec_{}", STANDARD.encode(&self.secret))
    }

    pub(super) fn previous_secret(&self) -> Option<(String, i64)> {
        self.previous
            .as_ref()
            .map(|(key, until)| (format!("whsec_{}", STANDARD.encode(key)), *until))
    }

    pub(super) fn with_previous_secret(mut self, encoded: &str, until: i64) -> Result<Self> {
        self.previous = Some((Self::decode_secret(encoded)?, until));
        Ok(self)
    }

    #[must_use]
    pub(super) fn rotate_from(mut self, old: &Self, until: i64) -> Self {
        self.previous = if self.secret == old.secret {
            old.previous.clone()
        } else {
            Some((old.secret.clone(), until))
        };
        self
    }

    /// Sign exactly the bytes supplied by the caller.
    ///
    /// # Errors
    ///
    /// Returns an error if the event ID cannot be represented as a webhook header.
    pub fn signed_headers(&self, event_id: &str, signed_at: i64, body: &[u8]) -> Result<HeaderMap> {
        if event_id.is_empty() || event_id.contains('.') {
            bail!("invalid webhook event identifier");
        }
        let timestamp = signed_at.to_string();
        let mut signature = Self::sign(&self.secret, event_id, &timestamp, body)?;
        if let Some((previous, until)) = &self.previous
            && signed_at < *until
        {
            signature.push(' ');
            signature.push_str(&Self::sign(previous, event_id, &timestamp, body)?);
        }
        let mut signature = Self::header(&signature)?;
        signature.set_sensitive(true);
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert("webhook-id", Self::header(event_id)?);
        headers.insert("webhook-timestamp", Self::header(&timestamp)?);
        headers.insert("webhook-signature", signature);
        headers.insert("x-mcp-subscription-id", Self::header(&self.id)?);
        Ok(headers)
    }

    fn header(value: &str) -> Result<HeaderValue> {
        HeaderValue::from_str(value).map_err(|_error| eyre!("invalid webhook header"))
    }

    fn sign(secret: &[u8], event_id: &str, timestamp: &str, body: &[u8]) -> Result<String> {
        let mut mac = Hmac::<Sha256>::new_from_slice(secret)
            .map_err(|_error| eyre!("invalid webhook signing key"))?;
        mac.update(event_id.as_bytes());
        mac.update(b".");
        mac.update(timestamp.as_bytes());
        mac.update(b".");
        mac.update(body);
        Ok(format!(
            "v1,{}",
            STANDARD.encode(mac.finalize().into_bytes())
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::WebhookSubscription;
    use reqwest::Url;

    const SECRET: &str = "whsec_MDEyMzQ1Njc4OWFiY2RlZmdoaWprbG1u";
    const EVENT_ID: &str = "evt_42";
    const TIMESTAMP: i64 = 1_770_000_000;
    const BODY: &[u8] = br#"{"eventId":"evt_42"}"#;
    const SIGNATURE: &str = "v1,90+QVTq4SrRQop6Km7z5p7ij9ZLUiUTzy3R8PkITJtQ=";

    #[test]
    fn signs_the_exact_bytes_using_standard_webhooks() {
        let subscription = WebhookSubscription::new(
            "sub_test".to_string(),
            Url::parse("https://example.com/webhook").unwrap(),
            SECRET,
        )
        .unwrap();
        let headers = subscription
            .signed_headers(EVENT_ID, TIMESTAMP, BODY)
            .unwrap();

        assert_eq!(headers["webhook-id"], EVENT_ID);
        assert_eq!(headers["webhook-timestamp"], TIMESTAMP.to_string());
        assert_eq!(headers["webhook-signature"], SIGNATURE);
        assert!(headers["webhook-signature"].is_sensitive());
        assert_eq!(headers["x-mcp-subscription-id"], "sub_test");
    }

    #[test]
    fn accepts_only_well_formed_callback_urls_and_secrets() {
        for url in [
            "http://example.com/webhook",
            "https://user:pass@example.com/webhook",
            "https://example.com/webhook#fragment",
        ] {
            drop(
                WebhookSubscription::new("test".to_string(), Url::parse(url).unwrap(), SECRET)
                    .expect_err("invalid callback URL"),
            );
        }
        for secret in ["x", "whsec_*&%%", "whsec_YQ=="] {
            drop(
                WebhookSubscription::new(
                    "test".to_string(),
                    Url::parse("https://example.com/webhook").unwrap(),
                    secret,
                )
                .expect_err("invalid webhook secret"),
            );
        }
    }

    #[test]
    fn signs_with_both_keys_until_rotation_expires() {
        let callback = Url::parse("https://example.com/webhook").unwrap();
        let old = WebhookSubscription::new("test".to_string(), callback.clone(), SECRET).unwrap();
        let new = WebhookSubscription::new(
            "test".to_string(),
            callback,
            "whsec_bm1sa2ppaGdmZWRjYmE5ODc2NTQzMjEw",
        )
        .unwrap();
        let rotated = new.clone().rotate_from(&old, TIMESTAMP + 1);
        let headers = rotated.signed_headers(EVENT_ID, TIMESTAMP, BODY).unwrap();
        let new_headers = new.signed_headers(EVENT_ID, TIMESTAMP, BODY).unwrap();

        assert_eq!(
            headers["webhook-signature"],
            format!(
                "{} {SIGNATURE}",
                new_headers["webhook-signature"].to_str().unwrap()
            ),
        );
        assert_eq!(
            rotated
                .signed_headers(EVENT_ID, TIMESTAMP + 1, BODY)
                .unwrap(),
            new.signed_headers(EVENT_ID, TIMESTAMP + 1, BODY).unwrap(),
        );
    }
}
