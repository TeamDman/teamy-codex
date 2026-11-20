use super::TrayEventSource;
use crate::telemetry::terminal_view::TerminalControl;
use crate::telemetry::terminal_view::TerminalState;
use crate::telemetry::windows_foundation::ConsoleState;
use crate::telemetry::windows_foundation::DesktopBackend;
use crate::telemetry::windows_foundation::DesktopSession;
use crate::telemetry::windows_foundation::TrayAction;
use crate::telemetry::windows_foundation::native::TrayEvent;
use eyre::Result;
use eyre::bail;
use std::io;

/// Routes typed tray actions into the same owned-console state used for cleanup.
#[derive(Debug)]
pub struct TrayControl<B, E> {
    session: DesktopSession<B>,
    events: E,
}

impl<B: DesktopBackend, E: TrayEventSource> TrayControl<B, E> {
    #[must_use]
    pub fn new(backend: B, events: E, state: ConsoleState) -> Self {
        Self {
            session: DesktopSession::new(backend, state),
            events,
        }
    }
    /// # Errors
    /// Returns the backend error if the explicit tray startup fails.
    pub fn activate(&mut self) -> io::Result<()> {
        self.session.activate()
    }
    /// Read one typed tray action without manipulating any console.
    /// # Errors
    /// Returns an error for queue loss, disconnection or native tray errors.
    pub fn next_action(&mut self) -> Result<Option<TrayAction>> {
        if self.events.dropped() != 0 {
            bail!("tray event queue overflow");
        }
        match self.events.next_event()? {
            Some(TrayEvent::Action(action)) => Ok(Some(action)),
            Some(TrayEvent::Error(error)) => {
                bail!("tray backend: {error}");
            }
            None => Ok(None),
        }
    }
    /// # Errors
    /// Returns any console restoration or tray removal failure.
    pub fn shutdown(&mut self) -> io::Result<()> {
        self.session.shutdown()
    }
    #[must_use]
    pub fn into_backend(self) -> B {
        self.session.into_backend()
    }
}

impl<B: DesktopBackend, E: TrayEventSource> TerminalControl for TrayControl<B, E> {
    fn poll(&mut self) -> Result<TerminalState> {
        if self.events.dropped() != 0 {
            bail!("tray event queue overflow");
        }
        for _ in 0..16 {
            match self.events.next_event()? {
                Some(TrayEvent::Action(TrayAction::Exit)) => return Ok(TerminalState::Exit),
                Some(TrayEvent::Action(action)) => {
                    self.session.handle(action)?;
                }
                Some(TrayEvent::Error(error)) => {
                    bail!("tray backend: {error}");
                }
                None => break,
            }
        }
        match self.session.console() {
            ConsoleState::OwnedVisible => Ok(TerminalState::Visible),
            ConsoleState::OwnedHidden => Ok(TerminalState::Hidden),
            ConsoleState::SharedOrConPty | ConsoleState::Unavailable => {
                bail!("tray telemetry requires an app-owned console");
            }
        }
    }
}
