/// Only the explicit UI mode creates a console; fixtures run without one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UiChildConsole {
    Hidden,
    NewConsole,
}
