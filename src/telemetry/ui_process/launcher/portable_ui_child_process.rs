use std::io;
use std::process::Child;
use std::process::ExitStatus;

#[derive(Debug)]
pub(in crate::telemetry::ui_process) struct PortableUiChildProcess(pub(super) Child);

impl PortableUiChildProcess {
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.0.try_wait()
    }
    pub fn kill(&mut self) -> io::Result<()> {
        self.0.kill()
    }
}
