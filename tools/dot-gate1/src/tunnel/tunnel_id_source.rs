use super::tunnel_id::TunnelId;
use eyre::Context;
use eyre::ensure;
use std::future::Future;
use teamy_broker_sdk::AcquireRequest;
use teamy_broker_sdk::Backend;
use teamy_broker_sdk::Client;

pub(super) enum TunnelIdSource {
    Literal(TunnelId),
    Broker {
        reference: String,
        expected: Option<TunnelId>,
    },
}

impl TunnelIdSource {
    pub(super) fn new(id: Option<String>, reference: Option<String>) -> eyre::Result<Self> {
        let expected = id.map(TunnelId::try_from).transpose()?;
        if let Some(reference) = reference {
            return Ok(Self::Broker {
                reference,
                expected,
            });
        }
        expected.map(Self::Literal).ok_or_else(|| {
            eyre::eyre!("set tunnel-id-ref in the Broker config or supply --tunnel-id")
        })
    }

    pub(super) async fn resolve(
        &self,
        client: &Client,
        account: &str,
        cancellation: impl Future<Output = ()>,
    ) -> eyre::Result<Option<TunnelId>> {
        let (reference, expected) = match self {
            Self::Literal(id) => return Ok(Some(id.clone())),
            Self::Broker {
                reference,
                expected,
            } => (reference, expected),
        };

        tokio::pin!(cancellation);
        let lease = tokio::select! {
            biased;
            () = &mut cancellation => return Ok(None),
            acquired = client.acquire(AcquireRequest {
                account: account.to_owned(),
                secret_ref: reference.clone(),
                purpose: "Resolve the Dot Gate 1 tunnel ID".to_owned(),
                requesting_app: "teamy-codex-dot-gate1".to_owned(),
                destination: "local tunnel selection".to_owned(),
                backend: Backend::Memory,
            }) => acquired?,
        };

        let resolved = lease.expose(|bytes| {
            let value = std::str::from_utf8(bytes)
                .map_err(|_| eyre::eyre!("invalid tunnel ID field encoding"))?;
            TunnelId::try_from(value.to_owned())
        });
        client
            .purge(Some(lease.lease_id.clone()))
            .await
            .wrap_err("could not purge the exact tunnel ID lease")?;

        let resolved = resolved??;
        ensure!(
            expected.as_ref().is_none_or(|value| value == &resolved),
            "configured tunnel ID does not match --tunnel-id"
        );
        Ok(Some(resolved))
    }
}
