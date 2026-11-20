/// Confidence is explicit when the producer instance was not identified.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToolCallCorrelation {
    Exact,
    SourceUnknown,
    MissingIdentity,
    Ambiguous,
    Unmatched,
    OtherEvent,
}
