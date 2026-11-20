use crossterm::cursor;
use crossterm::execute;
use crossterm::terminal;
use std::io::stdout;

pub(super) struct DashboardTerminalGuard;

impl DashboardTerminalGuard {
    pub(super) fn enter(once: bool) -> eyre::Result<Option<Self>> {
        if once {
            return Ok(None);
        }
        terminal::enable_raw_mode()?;
        let guard = Self;
        execute!(stdout(), terminal::EnterAlternateScreen, cursor::Hide)?;
        Ok(Some(guard))
    }
}

impl Drop for DashboardTerminalGuard {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
        let _ = execute!(stdout(), cursor::Show, terminal::LeaveAlternateScreen);
    }
}
