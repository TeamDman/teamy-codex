use super::config::DotGate1ConfigArgs;
#[cfg(all(windows, feature = "dot-gate1"))]
use super::run::DotGate1TunnelRunArgs;
#[cfg(all(windows, feature = "dot-jobs"))]
use super::wake::DotGate1WakeArgs;
use arbitrary::Arbitrary;
use facet::Facet;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum DotGate1Command {
    /// Manage the machine-local Broker account and 1Password field references.
    Config(DotGate1ConfigArgs),
    /// Run the approved Gate 1 tunnel while its Broker memory lease is valid.
    #[cfg(all(windows, feature = "dot-gate1"))]
    Run(DotGate1TunnelRunArgs),
    /// Run the Broker-managed Dot wake tunnel for an active local relay attempt.
    #[cfg(all(windows, feature = "dot-jobs"))]
    Wake(DotGate1WakeArgs),
}
