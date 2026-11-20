use super::TrayEventSink;

pub(super) struct TrayWindowState {
    pub(super) events: TrayEventSink,
    pub(super) taskbar_created: u32,
    pub(super) cleanup_error: Option<String>,
}
