use super::super::MAX_APP_BYTES;
use super::super::MAX_FRAME_BYTES;
use super::super::Message;
use super::super::UiChildConsole;
use super::super::launcher;
use super::super::read_next;
use super::super::write_message;
use super::UiChildEvent;
use super::managed_ui_child_process::stop_process;
use super::ui_child_session::UiChildSession;
use super::ui_child_stop_outcome::UiChildStopOutcome;
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::thread;
use std::thread::JoinHandle;
use std::time::Duration;

const QUEUE_CAPACITY: usize = 8;

/// One child at a time. The caller selects a trusted executable and console mode.
#[derive(Debug, Default)]
pub struct UiProcessSupervisor {
    generation: u64,
    session: Option<UiChildSession>,
    backpressure: u64,
}

impl UiProcessSupervisor {
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }
    #[must_use]
    pub fn backpressure(&self) -> u64 {
        self.backpressure
    }
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.session.is_some()
    }
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.session.as_ref().is_some_and(|session| {
            session.ready && session.outbound.is_some() && !session.termination_requested
        })
    }

    /// Spawn a child with private pipes; its UI must use separate terminal handles.
    /// # Errors
    /// Returns an error if a child already exists, generation overflows, or spawn fails.
    /// If setup fails after process creation, the supervisor may retain that child
    /// for bounded cleanup; check `is_running` and retry shutdown or poll.
    pub fn spawn(
        &mut self,
        program: &Path,
        args: &[OsString],
        console: UiChildConsole,
    ) -> io::Result<u64> {
        if self.session.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "UI child already exists",
            ));
        }
        let generation = self
            .generation
            .checked_add(1)
            .ok_or_else(|| io::Error::other("UI generation exhausted"))?;
        if !program.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "UI executable path must be absolute",
            ));
        }
        let launcher::LaunchedUiChild {
            process: child,
            input,
            output,
            bootstrap,
        } = launcher::spawn(program, args, console)?;
        let (out_tx, out_rx) = mpsc::sync_channel::<Message>(QUEUE_CAPACITY);
        let (in_tx, in_rx) = mpsc::sync_channel::<UiChildEvent>(QUEUE_CAPACITY);
        let overflow = Arc::new(AtomicBool::new(false));
        let writer_errors = in_tx.clone();
        let writer_overflow = Arc::clone(&overflow);
        let writer = start_writer(input, out_rx, writer_errors, writer_overflow);
        let writer = match writer {
            Ok(writer) => writer,
            Err(error) => {
                self.generation = generation;
                self.session = Some(UiChildSession::new(
                    child, bootstrap, None, in_rx, overflow, None, None,
                ));
                let cleanup = self.shutdown(Duration::ZERO);
                return Err(io::Error::other(format!(
                    "UI writer start: {error}; cleanup: {cleanup:?}"
                )));
            }
        };
        let reader_overflow = Arc::clone(&overflow);
        let reader = start_reader(output, in_tx, reader_overflow);
        let reader = match reader {
            Ok(reader) => reader,
            Err(error) => {
                drop(out_tx);
                self.generation = generation;
                self.session = Some(UiChildSession::new(
                    child,
                    bootstrap,
                    None,
                    in_rx,
                    overflow,
                    Some(writer),
                    None,
                ));
                let cleanup = self.shutdown(Duration::ZERO);
                return Err(io::Error::other(format!(
                    "UI reader start: {error}; cleanup: {cleanup:?}"
                )));
            }
        };
        self.generation = generation;
        self.session = Some(UiChildSession::new(
            child,
            bootstrap,
            Some(out_tx),
            in_rx,
            overflow,
            Some(writer),
            Some(reader),
        ));
        self.queue(Message::Hello { generation })?;
        Ok(generation)
    }

    /// Queue one message without blocking; a full queue is counted and reported.
    /// # Errors
    /// Returns an error for absent/stale/unready children or backpressure.
    pub fn queue(&mut self, message: Message) -> io::Result<()> {
        if !matches!(
            message,
            Message::Hello { .. }
                | Message::Close { .. }
                | Message::Record { .. }
                | Message::Gap { .. }
                | Message::AppEvent { .. }
        ) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid owner message",
            ));
        }
        if let Message::AppEvent { payload, .. } = &message
            && payload.len() > MAX_APP_BYTES
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "application message exceeds bound",
            ));
        }
        if message.generation() != self.generation {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "stale UI generation",
            ));
        }
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotConnected, "no UI child"))?;
        if !session.ready && !matches!(message, Message::Hello { .. } | Message::Close { .. }) {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "UI handshake incomplete",
            ));
        }
        let sequence = if let Message::Record {
            sequence, payload, ..
        } = &message
        {
            if payload.len() > MAX_FRAME_BYTES - 18 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "UI frame exceeds bound",
                ));
            }
            if *sequence <= session.sent {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "UI sequence must increase",
                ));
            }
            if session.outstanding.len() >= 64 {
                self.backpressure = self.backpressure.saturating_add(1);
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "UI acknowledgement window full",
                ));
            }
            Some(*sequence)
        } else {
            None
        };
        let sender = session
            .outbound
            .as_ref()
            .ok_or_else(|| io::Error::new(io::ErrorKind::BrokenPipe, "UI sender closed"))?;
        match sender.try_send(message) {
            Ok(()) => {
                if let Some(sequence) = sequence {
                    session.sent = sequence;
                    session.outstanding.push_back(sequence);
                }
                Ok(())
            }
            Err(mpsc::TrySendError::Full(_)) => {
                self.backpressure = self.backpressure.saturating_add(1);
                Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "UI delivery queue full",
                ))
            }
            Err(mpsc::TrySendError::Disconnected(_)) => Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "UI writer stopped",
            )),
        }
    }

    /// Poll messages and child exit without blocking. Stale or invalid replies are errors.
    /// # Errors
    /// Returns an error on queue overflow, malformed state or process wait failure.
    pub fn poll(&mut self) -> io::Result<Option<UiChildEvent>> {
        let Some(session) = self.session.as_mut() else {
            return Ok(None);
        };
        if session.overflow.swap(false, Ordering::AcqRel) {
            return Err(io::Error::other("UI event queue overflow"));
        }
        if let Ok(event) = session.inbound.try_recv() {
            return session.validate_reply(self.generation, event).map(Some);
        }
        if let Some(status) = session.child.try_wait()? {
            session.bootstrap.take();
            if !session.reader.as_ref().is_none_or(JoinHandle::is_finished) {
                return Ok(None);
            }
            if let Ok(event) = session.inbound.try_recv() {
                return session.validate_reply(self.generation, event).map(Some);
            }
            let mut finished = self
                .session
                .take()
                .ok_or_else(|| io::Error::other("UI session disappeared"))?;
            finished.outbound.take();
            for thread in [&mut finished.writer, &mut finished.reader] {
                if thread.as_ref().is_some_and(JoinHandle::is_finished)
                    && let Some(thread) = thread.take()
                {
                    let _ = thread.join();
                }
            }
            return Ok(Some(UiChildEvent::Exited(status)));
        }
        Ok(None)
    }

    /// Request close, then request termination only for this owned child at the deadline.
    /// If exit is not yet observed, retain the session and handle for polling or retry.
    /// # Errors
    /// Returns an error if the child cannot be stopped or reaped.
    pub fn shutdown(&mut self, timeout: Duration) -> io::Result<()> {
        if self.session.is_none() {
            return Ok(());
        }
        let _ = self.queue(Message::Close {
            generation: self.generation,
        });
        if let Some(session) = self.session.as_mut() {
            session.outbound.take();
        }
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| io::Error::other("UI session disappeared"))?;
        let outcome = stop_process(
            &mut session.child,
            &mut session.termination_requested,
            timeout,
        )?;
        if outcome != UiChildStopOutcome::TerminationPending {
            let mut session = self
                .session
                .take()
                .ok_or_else(|| io::Error::other("UI session disappeared"))?;
            for thread in [&mut session.writer, &mut session.reader] {
                if thread.as_ref().is_some_and(JoinHandle::is_finished)
                    && let Some(thread) = thread.take()
                {
                    let _ = thread.join();
                }
            }
        }
        match outcome {
            UiChildStopOutcome::Exited => Ok(()),
            UiChildStopOutcome::ForcedExited => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "owned UI child terminated after shutdown deadline",
            )),
            UiChildStopOutcome::TerminationPending => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "owned UI child termination requested; exit not yet observed",
            )),
        }
    }
}

impl Drop for UiProcessSupervisor {
    fn drop(&mut self) {
        if let Err(error) = self.shutdown(Duration::from_millis(250))
            && self.is_running()
        {
            tracing::error!(%error, "UI child cleanup incomplete; process may still be running");
        }
    }
}

fn start_writer(
    mut input: Box<dyn io::Write + Send>,
    outbound: mpsc::Receiver<Message>,
    errors: mpsc::SyncSender<UiChildEvent>,
    overflow: Arc<AtomicBool>,
) -> io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("ui-pipe-writer".into())
        .spawn(move || {
            while let Ok(message) = outbound.recv() {
                if let Err(error) = write_message(&mut input, &message) {
                    if errors
                        .try_send(UiChildEvent::Failed(format!("UI write: {error}")))
                        .is_err()
                    {
                        overflow.store(true, Ordering::Release);
                    }
                    break;
                }
            }
        })
}

fn start_reader(
    mut output: Box<dyn io::Read + Send>,
    inbound: mpsc::SyncSender<UiChildEvent>,
    overflow: Arc<AtomicBool>,
) -> io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("ui-pipe-reader".into())
        .spawn(move || {
            loop {
                let event = match read_next(&mut output) {
                    Ok(Some(message)) => UiChildEvent::Message(message),
                    Ok(None) => UiChildEvent::Disconnected,
                    Err(error) => UiChildEvent::Failed(format!("UI read: {error}")),
                };
                let stop = matches!(event, UiChildEvent::Failed(_) | UiChildEvent::Disconnected);
                if inbound.try_send(event).is_err() {
                    overflow.store(true, Ordering::Release);
                    break;
                }
                if stop {
                    break;
                }
            }
        })
}
