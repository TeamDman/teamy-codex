use super::TerminalControl;
use super::TerminalState;
use eyre::Result;

pub(super) struct AlwaysVisibleTerminal;
impl TerminalControl for AlwaysVisibleTerminal {
    fn poll(&mut self) -> Result<TerminalState> {
        Ok(TerminalState::Visible)
    }
}
