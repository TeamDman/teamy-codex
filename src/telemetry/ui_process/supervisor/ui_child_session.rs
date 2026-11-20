use super::super::Message;
use super::super::launcher::UiChildBootstrap;
use super::super::launcher::UiChildProcess;
use super::UiChildEvent;
use std::collections::VecDeque;
use std::io;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::thread::JoinHandle;

#[derive(Debug)]
pub(super) struct UiChildSession {
    pub(super) child: UiChildProcess,
    pub(super) bootstrap: Option<UiChildBootstrap>,
    pub(super) outbound: Option<mpsc::SyncSender<Message>>,
    pub(super) inbound: mpsc::Receiver<UiChildEvent>,
    pub(super) overflow: Arc<AtomicBool>,
    pub(super) writer: Option<JoinHandle<()>>,
    pub(super) reader: Option<JoinHandle<()>>,
    pub(super) ready: bool,
    pub(super) sent: u64,
    ack: u64,
    pub(super) outstanding: VecDeque<u64>,
    pub(super) termination_requested: bool,
}

impl UiChildSession {
    pub(super) fn new(
        child: UiChildProcess,
        bootstrap: Option<UiChildBootstrap>,
        outbound: Option<mpsc::SyncSender<Message>>,
        inbound: mpsc::Receiver<UiChildEvent>,
        overflow: Arc<AtomicBool>,
        writer: Option<JoinHandle<()>>,
        reader: Option<JoinHandle<()>>,
    ) -> Self {
        Self {
            child,
            bootstrap,
            outbound,
            inbound,
            overflow,
            writer,
            reader,
            ready: false,
            sent: 0,
            ack: 0,
            outstanding: VecDeque::new(),
            termination_requested: false,
        }
    }

    pub(super) fn validate_reply(
        &mut self,
        generation: u64,
        event: UiChildEvent,
    ) -> io::Result<UiChildEvent> {
        if let UiChildEvent::Message(message) = &event {
            if message.generation() != generation {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "stale UI reply"));
            }
            match message {
                Message::Ready { .. } if !self.ready => {
                    self.ready = true;
                    self.bootstrap.take();
                }
                Message::Ack { sequence, .. }
                    if self.ready
                        && *sequence >= self.ack
                        && self.outstanding.contains(sequence) =>
                {
                    self.ack = *sequence;
                    while self
                        .outstanding
                        .front()
                        .is_some_and(|sent| *sent <= *sequence)
                    {
                        self.outstanding.pop_front();
                    }
                }
                Message::Close { .. } | Message::Intent { .. } if self.ready => {}
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid UI reply",
                    ));
                }
            }
        }
        Ok(event)
    }
}
