use super::config::DotGate1ConfigArgs;
use arbitrary::Arbitrary;
use facet::Facet;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum DotGate1Command {
    /// Manage the machine-local Broker account and 1Password field references.
    Config(DotGate1ConfigArgs),
}
