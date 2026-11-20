use super::WebhookSubscription;
use chrono::DateTime;
use chrono::Utc;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use reqwest::Url;

#[derive(Facet)]
pub(super) struct StoredSubscription {
    id: String,
    url: String,
    secret: String,
    previous: Option<(String, i64)>,
    expires: i64,
}

impl StoredSubscription {
    pub fn encode(subscription: &WebhookSubscription, expires: DateTime<Utc>) -> Self {
        Self {
            id: subscription.id.clone(),
            url: subscription.url.to_string(),
            secret: subscription.encoded_secret(),
            previous: subscription.previous_secret(),
            expires: expires.timestamp_millis(),
        }
    }

    pub fn decode(self) -> Result<(WebhookSubscription, DateTime<Utc>)> {
        let expires = DateTime::from_timestamp_millis(self.expires)
            .ok_or_else(|| eyre!("invalid subscription expiration"))?;
        let url = Url::parse(&self.url).map_err(|_error| eyre!("invalid stored callback URL"))?;
        let mut sub = WebhookSubscription::new(self.id, url, &self.secret)?;
        if let Some((secret, until)) = self.previous {
            sub = sub.with_previous_secret(&secret, until)?;
        }
        Ok((sub, expires))
    }
}
