use super::gate1_broker_config::Gate1BrokerConfig;
use facet::Facet;

#[derive(Debug, Facet)]
pub(crate) struct Gate1BrokerConfigStatus {
    pub(crate) account_configured: bool,
    pub(crate) runtime_key_ref_configured: bool,
    pub(crate) tunnel_id_ref_configured: bool,
}

impl Gate1BrokerConfigStatus {
    pub(super) fn new(config: Option<&Gate1BrokerConfig>) -> Self {
        Self {
            account_configured: config.is_some(),
            runtime_key_ref_configured: config.is_some(),
            tunnel_id_ref_configured: config.is_some_and(|config| config.tunnel_id_ref.is_some()),
        }
    }
}
