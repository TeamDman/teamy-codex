use super::CALLER;
use super::CONNECTOR;
use super::NONCE;
use super::OTHER;
use facet::Facet;
use reqwest::Client;
use reqwest::StatusCode;
use std::process::Stdio;
use std::time::Duration;
use teamy_codex::dot_jobs::DeliveryPhase;
use teamy_codex::dot_jobs::DotJobClient;
use teamy_codex::dot_jobs::DotJobResultRequest;
use teamy_codex::dot_jobs::DotJobStatusRequest;
use teamy_codex::dot_jobs::JobId;
use teamy_codex::dot_jobs::JobPhase;
use teamy_codex::dot_jobs::JobResult;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::time::timeout;

pub(crate) async fn run_cli<T: Facet<'static>>(
    endpoint: &str,
    args: &[&str],
    prompt: Option<&str>,
) -> eyre::Result<T> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_teamy-codex"));
    command
        .env("TEAMY_DOT_JOBS_URL", endpoint)
        .env("TEAMY_DOT_JOBS_CALLER_TOKEN", CALLER)
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .args(["--debug", "--output-format", "json", "dot-jobs"])
        .args(args);
    let output = timeout(Duration::from_secs(10), async {
        let mut child = command.spawn()?;
        if let Some(prompt) = prompt {
            let mut stdin = child.stdin.take().expect("piped CLI stdin");
            stdin.write_all(prompt.as_bytes()).await?;
        }
        child.wait_with_output().await
    })
    .await??;
    let diagnostics = String::from_utf8_lossy(&output.stderr);
    assert!(!diagnostics.contains(NONCE), "diagnostics leaked job text");
    assert!(
        !diagnostics.contains(CALLER),
        "diagnostics leaked a credential"
    );
    assert!(
        output.status.success(),
        "Dot job command failed: {diagnostics}"
    );
    Ok(facet_json::from_slice(&output.stdout)?)
}

pub(crate) async fn verify_result(
    http: &Client,
    endpoint: &str,
    client: &DotJobClient,
    id: JobId,
) -> eyre::Result<()> {
    for token in [OTHER, CONNECTOR] {
        let denied = http
            .get(format!("{endpoint}/jobs/{id}/result"))
            .bearer_auth(token)
            .send()
            .await?;
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
    }
    let status = timeout(Duration::from_secs(5), async {
        loop {
            let status = DotJobStatusRequest { id }.execute(client).await?;
            if status.delivery != DeliveryPhase::Pending {
                return Ok::<_, eyre::Report>(status);
            }
        }
    })
    .await??;
    assert_eq!(status.phase, JobPhase::Completed);
    assert_eq!(status.delivery, DeliveryPhase::Accepted);
    assert!(status.delivery_elapsed_ms.is_some());
    let claim_elapsed = status.claim_elapsed_ms.expect("claimed elapsed time");
    let completion_elapsed = status
        .completion_elapsed_ms
        .expect("completed elapsed time");
    assert!(completion_elapsed >= claim_elapsed);
    let result = DotJobResultRequest { id }.execute(client).await?;
    assert_eq!(result.id, id);
    assert_eq!(result.reply.as_ref(), NONCE);

    let from_cli: JobResult = run_cli(endpoint, &["result", &id.to_string()], None).await?;
    assert_eq!(from_cli.id, id);
    assert_eq!(from_cli.reply.as_ref(), NONCE);
    Ok(())
}
