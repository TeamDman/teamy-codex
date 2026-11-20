use arbitrary::Arbitrary;
use facet::Facet;

#[derive(Facet, Arbitrary, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum UsageGroup {
    Thread,
    Model,
    Effort,
    Day,
}
