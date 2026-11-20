use super::super::launcher::UiChildProcess;
use super::ui_child_stop_outcome::UiChildStopOutcome;
use std::io;
use std::thread;
use std::time::Duration;
use std::time::Instant;

pub(super) trait ManagedUiChildProcess {
    fn has_exited(&mut self) -> io::Result<bool>;
    fn terminate(&mut self) -> io::Result<()>;
}

impl ManagedUiChildProcess for UiChildProcess {
    fn has_exited(&mut self) -> io::Result<bool> {
        Ok(self.try_wait()?.is_some())
    }
    fn terminate(&mut self) -> io::Result<()> {
        self.kill()
    }
}

// No wait occurs after requesting termination: a still-live process stays owned.
pub(super) fn stop_process(
    process: &mut impl ManagedUiChildProcess,
    termination_requested: &mut bool,
    timeout: Duration,
) -> io::Result<UiChildStopOutcome> {
    let deadline = Instant::now().checked_add(timeout).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "UI shutdown deadline exceeds clock range",
        )
    })?;
    loop {
        if process.has_exited()? {
            return Ok(UiChildStopOutcome::Exited);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        thread::sleep(remaining.min(Duration::from_millis(5)));
    }
    if *termination_requested {
        return Ok(UiChildStopOutcome::TerminationPending);
    }
    if let Err(error) = process.terminate() {
        return if process.has_exited()? {
            Ok(UiChildStopOutcome::Exited)
        } else {
            Err(error)
        };
    }
    *termination_requested = true;
    if process.has_exited()? {
        Ok(UiChildStopOutcome::ForcedExited)
    } else {
        Ok(UiChildStopOutcome::TerminationPending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct FakeProcess {
        exited: bool,
        exit_on_terminate: bool,
        terminate_fails: bool,
        terminations: usize,
    }
    impl ManagedUiChildProcess for FakeProcess {
        fn has_exited(&mut self) -> io::Result<bool> {
            Ok(self.exited)
        }
        fn terminate(&mut self) -> io::Result<()> {
            self.terminations += 1;
            if self.terminate_fails {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "injected failure",
                ));
            }
            self.exited = self.exit_on_terminate;
            Ok(())
        }
    }

    #[test]
    fn never_signalled_termination_is_bounded_and_retained_for_retry() {
        let mut process = FakeProcess::default();
        let mut requested = false;
        assert_eq!(
            stop_process(&mut process, &mut requested, Duration::ZERO).unwrap(),
            UiChildStopOutcome::TerminationPending
        );
        assert!(requested);
        assert_eq!(
            stop_process(&mut process, &mut requested, Duration::ZERO).unwrap(),
            UiChildStopOutcome::TerminationPending
        );
        assert_eq!(process.terminations, 1);
        process.exited = true;
        assert_eq!(
            stop_process(&mut process, &mut requested, Duration::ZERO).unwrap(),
            UiChildStopOutcome::Exited
        );
    }

    #[test]
    fn terminate_failure_does_not_report_exit_or_consume_retry() {
        let mut process = FakeProcess {
            terminate_fails: true,
            ..FakeProcess::default()
        };
        let mut requested = false;
        assert_eq!(
            stop_process(&mut process, &mut requested, Duration::ZERO)
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        assert!(!requested);
        assert!(!process.exited);
        process.terminate_fails = false;
        process.exit_on_terminate = true;
        assert_eq!(
            stop_process(&mut process, &mut requested, Duration::ZERO).unwrap(),
            UiChildStopOutcome::ForcedExited
        );
        assert_eq!(process.terminations, 2);
    }

    #[test]
    fn already_exited_child_is_not_terminated() {
        let mut process = FakeProcess {
            exited: true,
            ..FakeProcess::default()
        };
        let mut requested = false;
        assert_eq!(
            stop_process(&mut process, &mut requested, Duration::ZERO).unwrap(),
            UiChildStopOutcome::Exited
        );
        assert_eq!(process.terminations, 0);
    }
}
