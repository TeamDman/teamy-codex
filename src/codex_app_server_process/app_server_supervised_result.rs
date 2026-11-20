use std::thread::JoinHandle;

pub(super) struct AppServerSupervisedResult<T> {
    pub(super) response: eyre::Result<T>,
    pub(super) interrupt_worker: Option<JoinHandle<()>>,
    pub(super) interrupt_attempted: bool,
}
