use super::CALLER;
use super::NONCE;
use super::OTHER;
use super::delivered_dot_job_event::DeliveredDotJobEvent;
use super::mcp_endpoint::call_tool;
use super::mcp_endpoint::post_mcp;
use super::wire::McpClaimedJob;
use super::wire::McpEmptyObject;
use super::wire::McpJobCompletion;
use super::wire::McpJobEvent;
use super::wire::McpJobIdentity;
use super::wire::McpQueuedJobs;
use super::wire::McpRpcRequest;
use super::wire::McpToolArguments;
use super::wire::McpToolResult;
use reqwest::Client;
use reqwest::StatusCode;
use teamy_codex::dot_jobs::DotJobClient;
use teamy_codex::dot_jobs::DotJobStatusRequest;
use teamy_codex::dot_jobs::JobId;
use teamy_codex::dot_jobs::JobPhase;
use uuid::Uuid;

pub(crate) async fn assert_claim_denied(
    http: &Client,
    endpoint: &str,
    id: &JobId,
) -> eyre::Result<()> {
    let body = facet_json::to_vec(&McpRpcRequest {
        jsonrpc: "2.0",
        id: 1,
        method: "tools/call",
        params: McpToolArguments {
            name: "claim_job",
            arguments: McpJobIdentity { job_id: *id },
        },
    })?;
    for token in [OTHER, CALLER] {
        let denied = post_mcp(http, endpoint, token)
            .body(body.clone())
            .send()
            .await?;
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
    }
    Ok(())
}

pub(crate) async fn replay_event(
    http: &Client,
    endpoint: &str,
    event: &DeliveredDotJobEvent,
    claim_id: &str,
) -> eyre::Result<()> {
    // A receiver may process identical bytes again after a delivery retry.
    let replayed_event: McpJobEvent = facet_json::from_slice(&event.body)?;
    let duplicate_claim: McpToolResult<McpClaimedJob> = call_tool(
        http,
        endpoint,
        "claim_job",
        McpJobIdentity {
            job_id: replayed_event.data.job_id,
        },
    )
    .await?;
    assert_eq!(duplicate_claim.is_error, Some(true));
    let duplicate_completion: McpToolResult<McpJobIdentity> = call_tool(
        http,
        endpoint,
        "complete_job",
        McpJobCompletion {
            job_id: &replayed_event.data.job_id,
            claim_id,
            reply: "a second completion must not replace the original",
        },
    )
    .await?;
    assert_eq!(duplicate_completion.is_error, Some(true));
    Ok(())
}

pub(crate) async fn run_connector_work(
    http: &Client,
    endpoint: &str,
    client: &DotJobClient,
    id: &JobId,
    prompt: &str,
) -> eyre::Result<String> {
    let listed: McpToolResult<McpQueuedJobs> =
        call_tool(http, endpoint, "list_queued_jobs", McpEmptyObject {}).await?;
    assert_eq!(
        &listed.structured_content.expect("queued jobs").jobs[0].job_id,
        id
    );
    let claim: McpToolResult<McpClaimedJob> =
        call_tool(http, endpoint, "claim_job", McpJobIdentity { job_id: *id }).await?;
    assert_ne!(claim.is_error, Some(true));
    let claim = claim.structured_content.expect("claimed job");
    assert_eq!(&claim.job_id, id);
    assert_eq!(claim.prompt, prompt);
    let status = DotJobStatusRequest { id: *id };
    assert_eq!(status.execute(client).await?.phase, JobPhase::Claimed);

    let wrong_claim: McpToolResult<McpJobIdentity> = call_tool(
        http,
        endpoint,
        "complete_job",
        McpJobCompletion {
            job_id: id,
            claim_id: &Uuid::nil().to_string(),
            reply: "must not complete someone else's claim",
        },
    )
    .await?;
    assert_eq!(wrong_claim.is_error, Some(true));
    let status = DotJobStatusRequest { id: *id };
    assert_eq!(status.execute(client).await?.phase, JobPhase::Claimed);

    let complete: McpToolResult<McpJobIdentity> = call_tool(
        http,
        endpoint,
        "complete_job",
        McpJobCompletion {
            job_id: id,
            claim_id: &claim.claim_id,
            reply: NONCE,
        },
    )
    .await?;
    assert_ne!(complete.is_error, Some(true));
    assert_eq!(
        &complete.structured_content.expect("completed job").job_id,
        id
    );
    Ok(claim.claim_id)
}
