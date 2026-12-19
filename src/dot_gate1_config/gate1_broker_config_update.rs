use super::gate1_broker_config::Gate1BrokerConfig;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::fmt;

pub(crate) struct Gate1BrokerConfigUpdate {
    pub(crate) account: Option<String>,
    pub(crate) runtime_key_ref: Option<String>,
    pub(crate) tunnel_id_ref: Option<String>,
    pub(crate) clear_tunnel_id_ref: bool,
}

impl fmt::Debug for Gate1BrokerConfigUpdate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Gate1BrokerConfigUpdate([redacted])")
    }
}

impl Gate1BrokerConfigUpdate {
    pub(super) fn replaces_all(&self) -> bool {
        self.account.is_some()
            && self.runtime_key_ref.is_some()
            && (self.tunnel_id_ref.is_some() || self.clear_tunnel_id_ref)
    }

    pub(super) fn apply(self, previous: Option<Gate1BrokerConfig>) -> Result<Gate1BrokerConfig> {
        ensure!(
            self.account.is_some()
                || self.runtime_key_ref.is_some()
                || self.tunnel_id_ref.is_some()
                || self.clear_tunnel_id_ref,
            "supply at least one Gate 1 setting to change"
        );
        ensure!(
            !(self.clear_tunnel_id_ref && self.tunnel_id_ref.is_some()),
            "use either --tunnel-id-ref or --clear-tunnel-id-ref"
        );
        let previous = previous.unwrap_or_else(|| Gate1BrokerConfig {
            account: String::new(),
            runtime_key_ref: String::new(),
            tunnel_id_ref: None,
        });
        let config = Gate1BrokerConfig {
            account: self.account.unwrap_or(previous.account),
            runtime_key_ref: self.runtime_key_ref.unwrap_or(previous.runtime_key_ref),
            tunnel_id_ref: if self.clear_tunnel_id_ref {
                None
            } else {
                self.tunnel_id_ref.or(previous.tunnel_id_ref)
            },
        };
        if config.account.is_empty() || config.runtime_key_ref.is_empty() {
            return Err(eyre!(
                "the Gate 1 config requires both --account and --runtime-key-ref"
            ));
        }
        config.validate()?;
        Ok(config)
    }
}
