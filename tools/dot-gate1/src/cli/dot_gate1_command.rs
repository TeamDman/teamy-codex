use super::run::DotGate1TunnelRunArgs;
use facet::Facet;

#[derive(Facet)]
#[repr(u8)]
pub(super) enum DotGate1Command {
    Run(DotGate1TunnelRunArgs),
    /// Supervise the synthetic wake tunnel for the local Teamy Codex daemon.
    Wake(super::wake::DotGate1WakeArgs),
}
