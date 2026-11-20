use crate::cli::global_args::GlobalArgs;
use crate::cli::output::CliOutput;
use crate::codex_app_server_process::AppServerThreadTarget;
use crate::codex_app_server_process::run_turn_owned;
use crate::codex_app_server_stdio::AppServerTurnOutcome;
use arbitrary::Arbitrary;
use eyre::Context;
use eyre::ContextCompat;
use eyre::ensure;
use facet::Facet;
use figue as args;
use std::path::Path;
use std::process::Command;
use teamy_cancellation::CancellationScope;
use tokio::task::spawn_blocking;

#[derive(Facet, Arbitrary, Debug, PartialEq)]
pub struct AppServerThreadStartArgs {
    /// Existing working directory for the new persisted thread. Relative paths are resolved locally.
    #[facet(args::named)]
    pub cwd: String,

    /// Text prompt, at most 32 KiB. The turn runs in a read-only sandbox.
    #[facet(args::named)]
    pub prompt: String,

    /// Codex executable to launch. Defaults to `codex` on PATH.
    #[facet(args::named)]
    #[arbitrary(default)]
    pub codex_bin: Option<String>,
}

impl AppServerThreadStartArgs {
    /// # Errors
    ///
    /// Returns an error if the directory, owned child, protocol, or cancellation fails.
    pub async fn invoke(
        self,
        global_args: &GlobalArgs,
        cancellation: CancellationScope,
    ) -> eyre::Result<CliOutput> {
        let mut command = Command::new(self.codex_bin.as_deref().unwrap_or("codex"));
        command.args(["app-server", "--stdio"]);
        if let Some(codex_home) = global_args.codex_home.as_deref() {
            command.env("CODEX_HOME", codex_home);
        }
        let outcome = self.invoke_with_command(command, cancellation).await?;
        // A model turn is open-ended and can involve user-driven work or cancellation.
        Ok(CliOutput::facet(outcome, None))
    }

    async fn invoke_with_command(
        self,
        mut command: Command,
        cancellation: CancellationScope,
    ) -> eyre::Result<AppServerTurnOutcome> {
        let cwd = canonicalize_cwd(&self.cwd)?;
        let worker_cancellation = cancellation.clone();
        let outcome = spawn_blocking(move || {
            run_turn_owned(
                &mut command,
                AppServerThreadTarget::Start { cwd },
                self.prompt,
                &worker_cancellation,
            )
        })
        .await
        .wrap_err("app-server process owner panicked")??;
        Ok(outcome)
    }
}

fn canonicalize_cwd(input: &str) -> eyre::Result<String> {
    let directory = Path::new(input)
        .canonicalize()
        .wrap_err_with(|| format!("could not resolve working directory {input:?}"))?;
    ensure!(
        directory.is_dir(),
        "working directory {input:?} is not a directory"
    );
    Ok(directory
        .to_str()
        .wrap_err("canonical working directory is not valid UTF-8")?
        .to_owned())
}

#[cfg(test)]
mod cwd_tests {
    use super::canonicalize_cwd;
    use std::env::current_exe;

    #[test]
    fn rejects_a_file_as_working_directory() {
        let file = current_exe().unwrap();
        let error = canonicalize_cwd(file.to_str().unwrap()).unwrap_err();
        assert!(error.to_string().contains("is not a directory"));
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::AppServerThreadStartArgs;
    use crate::codex_app_server_stdio::AppServerTurnFinalStatus;
    use std::env::current_dir;
    use std::process::Command;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn start_command_sends_canonical_cwd_for_dot() {
        let cwd = current_dir().unwrap().canonicalize().unwrap();
        let args = AppServerThreadStartArgs {
            cwd: ".".to_owned(),
            prompt: "Describe this fixture".to_owned(),
            codex_bin: None,
        };
        let mut command = Command::new("powershell");
        command.env("EXPECTED_TEST_CWD", cwd);
        command.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$null = [Console]::In.ReadLine(); [Console]::Out.WriteLine('{\"id\":1,\"result\":{}}'); \
             $null = [Console]::In.ReadLine(); \
             $start = [Console]::In.ReadLine() | ConvertFrom-Json; \
             if ($start.method -ne 'thread/start' -or $start.params.ephemeral -ne $false -or $start.params.sandbox -ne 'read-only' -or $start.params.cwd -cne $env:EXPECTED_TEST_CWD) { exit 11 }; \
             [Console]::Out.WriteLine('{\"id\":2,\"result\":{\"thread\":{\"id\":\"thr_cli\",\"ephemeral\":false}}}'); \
             $turn = [Console]::In.ReadLine() | ConvertFrom-Json; \
             if ($turn.method -ne 'turn/start' -or $turn.params.approvalPolicy -ne 'on-request' -or $turn.params.sandboxPolicy.type -ne 'readOnly' -or $turn.params.sandboxPolicy.networkAccess -ne $false) { exit 12 }; \
             [Console]::Out.WriteLine('{\"id\":3,\"result\":{\"turn\":{\"id\":\"turn_cli\",\"status\":\"inProgress\"}}}'); \
             [Console]::Out.WriteLine('{\"id\":90,\"method\":\"item/commandExecution/requestApproval\",\"params\":{\"threadId\":\"thr_cli\",\"turnId\":\"turn_cli\"}}'); \
             $approval = [Console]::In.ReadLine() | ConvertFrom-Json; \
             if ($approval.id -ne 90 -or $approval.result.decision -ne 'decline') { exit 10 }; \
             [Console]::Out.WriteLine('{\"method\":\"turn/completed\",\"params\":{\"threadId\":\"thr_cli\",\"turn\":{\"id\":\"turn_cli\",\"status\":\"completed\"}}}'); \
             [Console]::In.ReadToEnd() | Out-Null",
        ]);
        let outcome = CancellationToken::new()
            .with_async_scope(|cancellation| args.invoke_with_command(command, cancellation))
            .await
            .unwrap();
        assert_eq!(outcome.thread_id, "thr_cli");
        assert_eq!(outcome.status, AppServerTurnFinalStatus::Completed);
        assert_eq!(outcome.requests_declined, 1);
        let rendered = facet_json::to_string(&outcome).unwrap();
        assert!(rendered.contains("\"status\":\"completed\""));
    }
}
