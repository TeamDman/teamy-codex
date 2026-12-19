use eyre::ensure;
use std::net::Ipv4Addr;
use std::net::SocketAddrV4;

pub(super) struct IssuerOrigin {
    origin: String,
    loopback: bool,
}

impl IssuerOrigin {
    pub(super) const fn is_loopback(&self) -> bool {
        self.loopback
    }
}

impl TryFrom<String> for IssuerOrigin {
    type Error = eyre::Report;

    fn try_from(value: String) -> eyre::Result<Self> {
        let host = value.strip_prefix("https://").unwrap_or_default();
        let host = host.strip_suffix('/').unwrap_or(host);
        let loopback = host == "127.0.0.1"
            || host
                .parse::<SocketAddrV4>()
                .is_ok_and(|address| *address.ip() == Ipv4Addr::LOCALHOST && address.port() != 0);
        let dns = host.len() <= 253
            && host.contains('.')
            && host.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            })
            && host
                .rsplit('.')
                .next()
                .is_some_and(|label| label.bytes().any(|byte| byte.is_ascii_alphabetic()));
        ensure!(
            loopback || dns,
            "OAuth issuer must be an HTTPS DNS origin or HTTPS 127.0.0.1 with an optional port"
        );
        Ok(Self {
            origin: format!("https://{}", host.to_ascii_lowercase()),
            loopback,
        })
    }
}

impl AsRef<str> for IssuerOrigin {
    fn as_ref(&self) -> &str {
        &self.origin
    }
}
