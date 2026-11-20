use std::io;
use std::os::windows::io::AsRawHandle;
use std::os::windows::io::OwnedHandle;
use std::os::windows::process::ExitStatusExt;
use std::process::ExitStatus;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::Foundation::WAIT_TIMEOUT;
use windows::Win32::System::Threading::GetExitCodeProcess;
use windows::Win32::System::Threading::TerminateProcess;
use windows::Win32::System::Threading::WaitForSingleObject;

#[derive(Debug)]
pub(in crate::telemetry::ui_process) struct WindowsUiChildProcess {
    pub(super) handle: OwnedHandle,
}
impl WindowsUiChildProcess {
    fn raw(&self) -> HANDLE {
        HANDLE(self.handle.as_raw_handle())
    }
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        // SAFETY: The process handle is owned and remains valid for the call.
        match unsafe { WaitForSingleObject(self.raw(), 0) } {
            WAIT_TIMEOUT => Ok(None),
            WAIT_OBJECT_0 => {
                let mut code = 0u32;
                // SAFETY: code is writable and the process handle is valid.
                unsafe { GetExitCodeProcess(self.raw(), &raw mut code) }
                    .map_err(io::Error::other)?;
                Ok(Some(ExitStatus::from_raw(code)))
            }
            _ => Err(io::Error::last_os_error()),
        }
    }
    pub fn kill(&mut self) -> io::Result<()> {
        // SAFETY: This handle refers only to the child this launcher created.
        unsafe { TerminateProcess(self.raw(), 1) }.map_err(io::Error::other)
    }
}
