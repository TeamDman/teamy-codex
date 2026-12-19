use eyre::ensure;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct TunnelId(String);

impl TryFrom<String> for TunnelId {
    type Error = eyre::Report;

    fn try_from(value: String) -> eyre::Result<Self> {
        ensure!(
            value.strip_prefix("tunnel_").is_some_and(|id| {
                id.len() == 32
                    && id
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            }),
            "expected the verified tunnel ID (tunnel_ followed by 32 lowercase hexadecimal digits)"
        );
        Ok(Self(value))
    }
}

impl AsRef<str> for TunnelId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}
