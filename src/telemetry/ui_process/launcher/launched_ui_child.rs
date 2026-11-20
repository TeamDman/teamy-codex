use super::UiChildBootstrap;
use super::UiChildProcess;
use std::io::Read;
use std::io::Write;

pub(in crate::telemetry::ui_process) struct LaunchedUiChild {
    pub process: UiChildProcess,
    pub input: Box<dyn Write + Send>,
    pub output: Box<dyn Read + Send>,
    pub bootstrap: Option<UiChildBootstrap>,
}
