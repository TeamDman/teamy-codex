/// The optional host controls visibility and may request a clean exit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerminalState {
    Visible,
    Hidden,
    Exit,
}
