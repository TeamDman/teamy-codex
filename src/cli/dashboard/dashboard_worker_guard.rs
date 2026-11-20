use teamy_cancellation::CancellationToken;

pub(super) struct DashboardWorkerGuard(pub(super) CancellationToken);

impl Drop for DashboardWorkerGuard {
    fn drop(&mut self) {
        self.0.request_cancel("dashboard observer closed");
    }
}
