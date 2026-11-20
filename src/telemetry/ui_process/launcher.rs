mod launched_ui_child;
#[cfg(not(windows))]
mod portable_ui_child_bootstrap;
#[cfg(not(windows))]
mod portable_ui_child_process;
mod ui_child_console;
#[cfg(windows)]
mod windows_launcher;

pub(super) use launched_ui_child::LaunchedUiChild;
#[cfg(not(windows))]
pub(super) use portable_ui_child_bootstrap::PortableUiChildBootstrap as UiChildBootstrap;
#[cfg(not(windows))]
pub(super) use portable_ui_child_process::PortableUiChildProcess as UiChildProcess;
#[cfg(not(windows))]
use std::ffi::OsString;
#[cfg(not(windows))]
use std::io;
#[cfg(not(windows))]
use std::path::Path;
pub use ui_child_console::UiChildConsole;
#[cfg(windows)]
pub(super) use windows_launcher::UiChildBootstrap;
#[cfg(windows)]
pub(super) use windows_launcher::UiChildProcess;
#[cfg(windows)]
pub(super) use windows_launcher::spawn;

#[cfg(not(windows))]
pub(super) fn spawn(
    program: &Path,
    args: &[OsString],
    _console: UiChildConsole,
) -> io::Result<LaunchedUiChild> {
    use std::process::Command;
    use std::process::Stdio;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(io::Error::other("missing child pipe"));
    };
    Ok(LaunchedUiChild {
        process: PortableUiChildProcess(child),
        input: Box::new(input),
        output: Box::new(output),
        bootstrap: None,
    })
}
