use super::EVENT_NAME;
use super::SIGNED_AT;
use super::wire::McpJobEvent;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hmac::Hmac;
use hmac::Mac;
use reqwest::header::HeaderMap;
use sha2::Sha256;

#[derive(Debug)]
pub(crate) struct DeliveredDotJobEvent {
    pub(super) event_id: String,
    pub(crate) body: Vec<u8>,
    pub(super) headers: HeaderMap,
}

impl DeliveredDotJobEvent {
    pub(crate) fn verify(&self, subscription_id: &str) -> eyre::Result<McpJobEvent> {
        assert_eq!(self.headers["webhook-id"], self.event_id);
        assert_eq!(self.headers["webhook-timestamp"], SIGNED_AT.to_string());
        assert_eq!(
            self.headers["x-mcp-subscription-id"].to_str()?,
            subscription_id
        );
        let signature = self.headers["webhook-signature"]
            .to_str()?
            .strip_prefix("v1,")
            .expect("Standard Webhooks version");
        let mut mac = Hmac::<Sha256>::new_from_slice(&[0; 32]).expect("32-byte test key");
        mac.update(format!("{}.{SIGNED_AT}.", self.event_id).as_bytes());
        mac.update(&self.body);
        mac.verify_slice(&STANDARD.decode(signature)?)
            .expect("valid signature over the delivered bytes");
        let event_body: McpJobEvent = facet_json::from_slice(&self.body)?;
        assert_eq!(event_body.event_id, self.event_id);
        assert_eq!(event_body.name, EVENT_NAME);
        Ok(event_body)
    }
}
