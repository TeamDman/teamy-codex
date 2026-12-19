//! Fixed local launch operations. No command text, paths or shell supplied by
//! callers. Detached `CreateProcessW` with `bInheritHandles = false` guarantees
//! a spawned daemon never inherits parent stdout/stderr pipes or lock handles.

#[cfg(windows)]
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use std::env;
#[cfg(windows)]
use std::ffi::OsStr;
use std::fmt;
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::path::PathBuf;
use uuid::Uuid;
#[cfg(windows)]
use windows::Win32::Foundation::HANDLE;
#[cfg(windows)]
use windows::Win32::Foundation::WAIT_OBJECT_0;
#[cfg(windows)]
use windows::Win32::Foundation::WAIT_TIMEOUT;
#[cfg(windows)]
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
#[cfg(windows)]
use windows::Win32::System::Threading::CreateProcessW;
#[cfg(windows)]
use windows::Win32::System::Threading::GetExitCodeProcess;
#[cfg(windows)]
use windows::Win32::System::Threading::PROCESS_INFORMATION;
#[cfg(windows)]
use windows::Win32::System::Threading::STARTUPINFOW;
#[cfg(windows)]
use windows::Win32::System::Threading::TerminateProcess;
#[cfg(windows)]
use windows::Win32::System::Threading::WaitForSingleObject;
#[cfg(windows)]
use windows::core::Owned;
#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::core::PWSTR;

#[derive(Debug, Clone, Copy)]
pub enum Action {
    EnsureRunning,
    Daemon,
}

impl Action {
    /// Locate the sibling `teamy-codex` executable (or current executable for `Daemon`).
    ///
    /// # Errors
    /// Returns an error if the current executable cannot be resolved or the sibling
    /// binary does not exist.
    pub fn executable(self) -> Result<PathBuf> {
        let exe = env::current_exe()?;
        match self {
            Self::Daemon => Ok(exe),
            Self::EnsureRunning => {
                let path = exe.with_file_name(format!("teamy-codex{}", env::consts::EXE_SUFFIX));
                ensure!(
                    path.is_file(),
                    "expected a co-installed Teamy Codex executable at {}",
                    path.display()
                );
                Ok(path)
            }
        }
    }

    /// Spawn the managed relay action using the default settings root.
    ///
    /// # Errors
    /// Returns an error when the platform is unsupported or spawning fails.
    pub fn spawn(self, id: Uuid) -> Result<Process> {
        self.spawn_in(id, None)
    }

    /// Spawn the managed relay action with an optional settings root override.
    ///
    /// # Errors
    /// Returns an error when the platform is unsupported or spawning fails.
    #[cfg(windows)]
    pub fn spawn_in(self, id: Uuid, config_dir: Option<&Path>) -> Result<Process> {
        let executable = self.executable()?;
        let verb = match self {
            Self::Daemon => "daemon",
            Self::EnsureRunning => "ensure-running",
        };
        let app = encode_wide_nul(executable.as_os_str())?;
        let connection = id.to_string();
        let mut command = Vec::new();
        append_quoted_wide(&mut command, executable.as_os_str())?;
        for arg in ["dot-jobs", verb, "--connection", connection.as_str()] {
            command.push(u16::from(b' '));
            append_quoted_wide(&mut command, OsStr::new(arg))?;
        }
        if let Some(dir) = config_dir {
            command.push(u16::from(b' '));
            append_quoted_wide(&mut command, OsStr::new("--config-dir"))?;
            command.push(u16::from(b' '));
            append_quoted_wide(&mut command, dir.as_os_str())?;
        }
        command.push(0);

        let startup = STARTUPINFOW {
            cb: u32::try_from(size_of::<STARTUPINFOW>())
                .wrap_err("STARTUPINFOW size overflowed u32")?,
            ..STARTUPINFOW::default()
        };
        let mut info = PROCESS_INFORMATION::default();
        // SAFETY: `app` is NUL-terminated, `command` is a writable NUL-terminated buffer,
        // `startup.cb` matches `STARTUPINFOW`, and `bInheritHandles` is false so the child
        // cannot retain caller pipes or file locks.
        unsafe {
            CreateProcessW(
                PCWSTR(app.as_ptr()),
                Some(PWSTR(command.as_mut_ptr())),
                None,
                None,
                false,
                CREATE_NO_WINDOW,
                None,
                None,
                &raw const startup,
                &raw mut info,
            )
        }
        .wrap_err_with(|| format!("could not launch {}", executable.display()))?;
        // SAFETY: `CreateProcessW` succeeded and returned an owned primary thread handle.
        let _thread = unsafe { Owned::new(info.hThread) };
        // SAFETY: `CreateProcessW` succeeded and returned an owned process handle.
        let process = unsafe { Owned::new(info.hProcess) };
        Ok(Process(process))
    }

    /// Spawn the managed relay action with an optional settings root override.
    ///
    /// # Errors
    /// Returns an error on non-Windows platforms.
    #[cfg(not(windows))]
    pub fn spawn_in(self, _id: Uuid, _config_dir: Option<&Path>) -> Result<Process> {
        Err(eyre::eyre!("managed pairing requires Windows"))
    }
}

#[cfg(windows)]
pub struct Process(Owned<HANDLE>);

#[cfg(not(windows))]
pub struct Process(());

impl fmt::Debug for Process {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Process").finish_non_exhaustive()
    }
}

impl Process {
    /// Non-blocking exit check returning the exit code if the child has exited.
    ///
    /// # Errors
    /// Returns an error if the OS process status query fails.
    #[cfg(windows)]
    pub fn try_wait(&mut self) -> Result<Option<u32>> {
        // SAFETY: `self.0` is an open owned Windows process handle.
        let wait = unsafe { WaitForSingleObject(*self.0, 0) };
        if wait == WAIT_TIMEOUT {
            return Ok(None);
        }
        ensure!(
            wait == WAIT_OBJECT_0,
            "could not poll Dot launcher process status: {wait:?}"
        );
        let mut code = 0u32;
        // SAFETY: `self.0` is an open owned Windows process handle and `code` is writable.
        unsafe { GetExitCodeProcess(*self.0, &raw mut code) }
            .wrap_err("could not read Dot launcher exit code")?;
        Ok(Some(code))
    }

    /// Non-blocking exit check returning the exit code if the child has exited.
    ///
    /// # Errors
    /// Returns an error on non-Windows platforms.
    #[cfg(not(windows))]
    pub fn try_wait(&mut self) -> Result<Option<u32>> {
        Err(eyre::eyre!("managed pairing requires Windows"))
    }

    /// Terminate and reap the child process if it is still running.
    ///
    /// # Errors
    /// Returns an error if termination fails while the child is still alive.
    #[cfg(windows)]
    pub fn terminate(&mut self) -> Result<()> {
        if self.try_wait()?.is_none() {
            // SAFETY: `self.0` is an open owned Windows process handle.
            let result = unsafe { TerminateProcess(*self.0, 1) };
            if let Err(error) = result
                && self.try_wait()?.is_none()
            {
                return Err(error).wrap_err("could not terminate Dot launcher process");
            }
            // SAFETY: `self.0` is an open owned Windows process handle.
            let wait = unsafe { WaitForSingleObject(*self.0, 5_000) };
            if wait != WAIT_OBJECT_0 {
                tracing::warn!(
                    ?wait,
                    "timed out waiting for terminated Dot launcher to exit"
                );
            }
        }
        Ok(())
    }

    /// Terminate and reap the child process if it is still running.
    ///
    /// # Errors
    /// Returns an error on non-Windows platforms.
    #[cfg(not(windows))]
    pub fn terminate(&mut self) -> Result<()> {
        Err(eyre::eyre!("managed pairing requires Windows"))
    }
}

#[cfg(windows)]
fn encode_wide_nul(value: &OsStr) -> Result<Vec<u16>> {
    let mut wide: Vec<u16> = value.encode_wide().collect();
    ensure!(
        !wide.contains(&0),
        "launch argument contains an interior NUL character"
    );
    wide.push(0);
    Ok(wide)
}

#[cfg(windows)]
fn append_quoted_wide(out: &mut Vec<u16>, value: &OsStr) -> Result<()> {
    let units: Vec<u16> = value.encode_wide().collect();
    ensure!(
        !units.contains(&0),
        "launch argument contains an interior NUL character"
    );
    let needs_quotes =
        units.is_empty() || units.iter().any(|unit| matches!(*unit, 0x20 | 0x09 | 0x22));
    if !needs_quotes {
        out.extend_from_slice(&units);
        return Ok(());
    }
    out.push(u16::from(b'"'));
    let mut backslashes = 0usize;
    for unit in units {
        if unit == u16::from(b'\\') {
            backslashes += 1;
        } else if unit == u16::from(b'"') {
            for _ in 0..=(backslashes * 2) {
                out.push(u16::from(b'\\'));
            }
            out.push(u16::from(b'"'));
            backslashes = 0;
        } else {
            for _ in 0..backslashes {
                out.push(u16::from(b'\\'));
            }
            backslashes = 0;
            out.push(unit);
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push(u16::from(b'\\'));
    }
    out.push(u16::from(b'"'));
    Ok(())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn quote(value: &str) -> String {
        let mut wide = Vec::new();
        append_quoted_wide(&mut wide, OsStr::new(value)).unwrap();
        String::from_utf16(&wide).unwrap()
    }

    #[test]
    fn windows_command_line_quoting_handles_spaces_and_trailing_backslashes() {
        assert_eq!(quote("plain"), "plain");
        assert_eq!(
            quote(r"C:\Program Files\Teamy\"),
            r#""C:\Program Files\Teamy\\""#
        );
        assert_eq!(quote(r#"a"b"#), r#""a\"b""#);
        assert_eq!(quote(""), r#""""#);
    }
}
