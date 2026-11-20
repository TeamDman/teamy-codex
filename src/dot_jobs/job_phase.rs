use facet::Facet;

/// The connector's progress through a job.
#[derive(Clone, Copy, Debug, Eq, Facet, PartialEq)]
#[repr(u8)]
#[facet(rename_all = "snake_case")]
pub enum JobPhase {
    Queued,
    Claimed,
    Completed,
}
