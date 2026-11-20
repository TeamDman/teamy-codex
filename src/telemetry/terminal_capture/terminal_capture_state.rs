use std::collections::VecDeque;

#[derive(Debug)]
pub(super) struct TerminalCaptureState {
    pub(super) active: bool,
    pub(super) next: u64,
    pub(super) dropped: u64,
    pub(super) records: VecDeque<(u64, String)>,
}

impl Default for TerminalCaptureState {
    fn default() -> Self {
        Self {
            active: true,
            next: 0,
            dropped: 0,
            records: VecDeque::new(),
        }
    }
}
