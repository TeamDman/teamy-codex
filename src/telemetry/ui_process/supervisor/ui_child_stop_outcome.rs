#[derive(Debug, Eq, PartialEq)]
pub(super) enum UiChildStopOutcome {
    Exited,
    ForcedExited,
    TerminationPending,
}
