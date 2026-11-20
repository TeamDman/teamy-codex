use std::ffi::c_void;
use std::io;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Threading::CreateEventW;
use windows::Win32::System::Threading::SetEvent;

/// A process-owned kernel event shared by the caller and message thread.
#[derive(Debug)]
pub(super) struct TrayShutdownEvent(isize);
impl TrayShutdownEvent {
    pub(super) fn new() -> io::Result<Self> {
        // SAFETY: No security attributes or name are supplied; the returned handle is owned here.
        let handle = unsafe { CreateEventW(None, true, false, None) }.map_err(io::Error::other)?;
        Ok(Self(handle.0 as isize))
    }
    pub(super) fn handle(&self) -> HANDLE {
        HANDLE(self.0 as *mut c_void)
    }
    pub(super) fn signal(&self) -> io::Result<()> {
        // SAFETY: The Arc-shared handle remains alive throughout the call.
        unsafe { SetEvent(self.handle()) }.map_err(io::Error::other)
    }
}
impl Drop for TrayShutdownEvent {
    fn drop(&mut self) {
        // SAFETY: The last Arc is gone; this is the unique close of the owned event handle.
        let _ = unsafe { CloseHandle(self.handle()) };
    }
}
