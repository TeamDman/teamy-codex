#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TerminalNavigationScreen {
    #[default]
    Overview,
    Detail {
        scroll: usize,
    },
}
