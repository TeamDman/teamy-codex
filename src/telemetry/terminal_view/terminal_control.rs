use super::TerminalState;
use eyre::Result;

pub trait TerminalControl {
    /// # Errors
    /// Returns an error if the host cannot deliver or apply its control events.
    fn poll(&mut self) -> Result<TerminalState>;
}
