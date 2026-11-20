use std::os::windows::io::OwnedHandle;

/// Parent copies of child ends are held only until Ready or child exit.
#[derive(Debug)]
pub(in crate::telemetry::ui_process) struct WindowsUiChildBootstrap {
    pub(super) _input: OwnedHandle,
    pub(super) _output: OwnedHandle,
}
