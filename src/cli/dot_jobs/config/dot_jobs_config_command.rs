use super::check::DotJobsConfigCheckArgs;
use super::clear::DotJobsConfigClearArgs;
use super::set::DotJobsConfigSetArgs;
use super::show::DotJobsConfigShowArgs;
use arbitrary::Arbitrary;
use facet::Facet;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum DotJobsConfigCommand {
    /// Select a routing UUID or create one on first use.
    Set(DotJobsConfigSetArgs),
    /// Report configured fields without revealing routing values.
    Show(DotJobsConfigShowArgs),
    /// Validate the selection and inspect local pairing without launching.
    Check(DotJobsConfigCheckArgs),
    /// Forget the selection without removing any Broker references.
    Clear(DotJobsConfigClearArgs),
}
