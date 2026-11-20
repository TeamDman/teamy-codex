use super::result::DotJobsResultArgs;
use super::serve::DotJobsServeArgs;
use super::status::DotJobsStatusArgs;
use super::submit::DotJobsSubmitArgs;
use arbitrary::Arbitrary;
use facet::Facet;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum DotJobsCommand {
    Serve(DotJobsServeArgs),
    Submit(DotJobsSubmitArgs),
    Status(DotJobsStatusArgs),
    Result(DotJobsResultArgs),
}
