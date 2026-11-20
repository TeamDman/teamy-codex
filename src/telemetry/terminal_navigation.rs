//! Selection and detail navigation over a bounded telemetry history.
mod terminal_navigation;
mod terminal_navigation_screen;

pub use terminal_navigation::TerminalNavigation;
pub use terminal_navigation::TerminalNavigation as Navigation;
pub use terminal_navigation_screen::TerminalNavigationScreen;
pub use terminal_navigation_screen::TerminalNavigationScreen as Screen;
