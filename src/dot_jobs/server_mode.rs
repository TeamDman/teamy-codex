#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ServerMode {
    Jobs,
    Excerpts,
    SyntheticWake,
    VoicePush,
}

impl ServerMode {
    pub(super) const fn is_jobs(self) -> bool {
        matches!(self, Self::Jobs)
    }

    pub(super) const fn is_excerpts(self) -> bool {
        matches!(self, Self::Excerpts)
    }

    pub(super) const fn is_synthetic_wake(self) -> bool {
        matches!(self, Self::SyntheticWake)
    }

    pub(super) const fn is_voice_push(self) -> bool {
        matches!(self, Self::VoicePush)
    }

    pub(super) const fn is_tunnel_mcp_only(self) -> bool {
        matches!(self, Self::SyntheticWake | Self::VoicePush)
    }
}
