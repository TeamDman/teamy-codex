use eyre::Context;
use std::process::Child;

#[derive(Debug)]
pub(super) struct OwnedAppServerChild {
    pub(super) child: Child,
    pub(super) reaped: bool,
}

impl OwnedAppServerChild {
    pub(super) fn terminate_and_reap(&mut self) -> eyre::Result<()> {
        if self.child.try_wait()?.is_none()
            && let Err(error) = self.child.kill()
        {
            // The child may exit between `try_wait` and `kill`.
            if self.child.try_wait()?.is_none() {
                return Err(error).wrap_err("could not terminate Codex app-server child");
            }
        }
        self.child
            .wait()
            .wrap_err("could not reap Codex app-server child")?;
        self.reaped = true;
        Ok(())
    }
}

impl Drop for OwnedAppServerChild {
    fn drop(&mut self) {
        if !self.reaped {
            let _ = self.terminate_and_reap();
        }
    }
}
