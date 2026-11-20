use super::history::UsageHistoryArgs;
use super::records::UsageRecordsArgs;
use super::snapshots::UsageSnapshotsArgs;
use arbitrary::Arbitrary;
use facet::Facet;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
#[repr(u8)]
pub enum UsageCommand {
    History(UsageHistoryArgs),
    Snapshots(UsageSnapshotsArgs),
    Records(UsageRecordsArgs),
}
