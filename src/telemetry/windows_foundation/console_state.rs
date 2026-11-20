/// The caller must establish ownership; inherited and `ConPTY` hosts are shared.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConsoleState {
    OwnedVisible,
    OwnedHidden,
    SharedOrConPty,
    Unavailable,
}
