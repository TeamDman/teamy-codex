use super::clear::DotGate1ConfigClearArgs;
use super::set::DotGate1ConfigSetArgs;
use super::show::DotGate1ConfigShowArgs;
use arbitrary::Arbitrary;
use facet::Facet;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum DotGate1ConfigCommand {
    /// Validate saved references offline. Does not request a Broker lease.
    Check(super::check::DotGate1ConfigCheckArgs),
    /// Save or update the local Gate 1 configuration.
    Set(DotGate1ConfigSetArgs),
    /// Report which fields are configured without displaying the values.
    Show(DotGate1ConfigShowArgs),
    /// Remove the local Gate 1 configuration file.
    Clear(DotGate1ConfigClearArgs),
}
