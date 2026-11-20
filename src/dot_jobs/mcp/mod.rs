//! Streamable HTTP JSON-RPC and the MCP Events extension.

mod claim_result;
mod complete_params;
mod complete_result;
mod empty;
mod initialize_result;
mod job_event;
mod job_reference;
mod mcp_capabilities;
mod mcp_catalog;
mod queued_jobs;
mod rpc_error;
mod rpc_failure;
mod rpc_request;
mod rpc_success;
mod subscription_delivery;
mod subscription_params;
mod subscription_result;
mod tool_call;
mod tool_result;
mod tool_text;

use super::DotJobServer;
use super::JOB_EVENT;
use super::JobPhase;
use super::WebhookSubscription;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::response::Response;
use chrono::TimeDelta;
use chrono::Utc;
use claim_result::ClaimResult;
use complete_params::CompleteParams;
use complete_result::CompleteResult;
use empty::Empty;
use facet::Facet;
use facet_json::RawJson;
use initialize_result::InitializeResult;
pub(super) use job_event::JobEvent;
pub(super) use job_reference::JobReference;
use mcp_capabilities::McpCapabilities;
use queued_jobs::QueuedJobs;
use reqwest::Url;
use rpc_error::RpcError;
use rpc_failure::RpcFailure;
use rpc_request::RpcRequest;
use rpc_success::RpcSuccess;
use sha2::Digest;
use sha2::Sha256;
use std::collections::BTreeMap;
use std::str::from_utf8;
use subscription_params::SubscriptionParams;
use subscription_result::SubscriptionResult;
use tool_call::ToolCall;
use tool_result::ToolResult;
use tool_text::ToolText;

const PROTOCOL: &str = "2025-03-26";

pub(super) async fn handle(
    State(server): State<DotJobServer>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !server.connector_allowed(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(body) = from_utf8(&body) else {
        return error(None, -32700, "Invalid JSON");
    };
    let Ok(request) = facet_json::from_str_borrowed::<RpcRequest<'_>>(body) else {
        return error(None, -32600, "Invalid request");
    };
    if request.jsonrpc != "2.0" {
        return error(None, -32600, "Invalid request");
    }
    let Some(id) = request.id else {
        return StatusCode::ACCEPTED.into_response();
    };
    if !valid_rpc_id(&id) {
        return error(None, -32600, "Invalid request ID");
    }
    let params = request.params.as_ref().map_or("{}", AsRef::as_ref);
    match request.method {
        "initialize" => success(
            id,
            InitializeResult {
                protocol_version: PROTOCOL,
                capabilities: McpCapabilities {
                    tools: Empty {},
                    events: Empty {},
                },
                server_info: BTreeMap::from([
                    ("name", "teamy-dot-jobs"),
                    ("version", env!("CARGO_PKG_VERSION")),
                ]),
            },
        ),
        "ping" => success(id, Empty {}),
        "events/list" => success(id, mcp_catalog::EVENTS),
        "events/subscribe" => subscribe(&server, params, id).await,
        "events/unsubscribe" => unsubscribe(&server, params, id).await,
        "tools/list" => success(id, mcp_catalog::TOOLS),
        "tools/call" => match facet_json::from_str_borrowed::<ToolCall<'_>>(params) {
            Ok(call) => success(id, call_tool(&server, &call)),
            Err(_) => error(Some(id), -32602, "Invalid tool call"),
        },
        _ => error(Some(id), -32601, "Method not found"),
    }
}

fn valid_rpc_id(id: &RawJson<'_>) -> bool {
    id.as_ref().starts_with('"') || id.as_ref().parse::<i64>().is_ok()
}

fn call_tool(server: &DotJobServer, call: &ToolCall<'_>) -> ToolResult {
    let arguments = call.arguments.as_ref().map_or("{}", AsRef::as_ref);
    let result = match call.name {
        "list_queued_jobs" => {
            let mut jobs = server.queued_jobs();
            jobs.sort_unstable_by_key(ToString::to_string);
            tool_payload(&QueuedJobs {
                jobs: jobs
                    .into_iter()
                    .map(|job_id| JobReference { job_id })
                    .collect(),
            })
        }
        "claim_job" => claim(server, arguments),
        "complete_job" => complete(server, arguments),
        _ => Err("Unknown tool"),
    };
    let is_error = result.is_err();
    let (text, structured_content) = match result {
        Ok(payload) => (payload.clone(), Some(RawJson::from_owned(payload))),
        Err(message) => (message.to_owned(), None),
    };
    ToolResult {
        content: [ToolText { kind: "text", text }],
        structured_content,
        is_error,
    }
}

fn claim(server: &DotJobServer, params: &str) -> Result<String, &'static str> {
    let JobReference { job_id } =
        facet_json::from_str(params).map_err(|_error| "Invalid job ID")?;
    let (claim_id, prompt) = server.claim(job_id)?;
    tool_payload(&ClaimResult {
        job_id,
        claim_id,
        prompt,
    })
}

fn complete(server: &DotJobServer, params: &str) -> Result<String, &'static str> {
    let CompleteParams {
        job_id,
        claim_id,
        reply,
    } = facet_json::from_str(params).map_err(|_error| "Invalid completion parameters")?;
    server.complete(job_id, claim_id, reply)?;
    tool_payload(&CompleteResult {
        job_id,
        phase: JobPhase::Completed,
    })
}

fn tool_payload<'a>(value: &impl Facet<'a>) -> Result<String, &'static str> {
    facet_json::to_string(value).map_err(|_error| "Could not encode tool result")
}

fn callback_url(params: &SubscriptionParams<'_>) -> Option<Url> {
    if params.name != JOB_EVENT
        || params.delivery.mode != "webhook"
        || params
            .cursor
            .as_ref()
            .is_some_and(|cursor| cursor.as_ref() != "null")
    {
        return None;
    }
    let url = Url::parse(params.delivery.url).ok()?;
    WebhookSubscription::validate_url(&url).ok()?;
    Some(url)
}

async fn subscribe(server: &DotJobServer, params: &str, id: RawJson<'_>) -> Response {
    let Ok(params) = facet_json::from_str_borrowed::<SubscriptionParams<'_>>(params) else {
        return error(Some(id), -32602, "Invalid event subscription");
    };
    let Some(url) = callback_url(&params) else {
        return error(Some(id), -32602, "Invalid event subscription");
    };
    let Some(secret) = params.delivery.secret else {
        return error(Some(id), -32602, "Missing webhook secret");
    };
    // The dedicated connector principal owns this queue. Its subscription
    // identity includes the callback and the only supported event.
    let key = format!("dot-test-connector\n{JOB_EVENT}\n{url}\n{{}}");
    let sub_id = format!("sub_{:x}", Sha256::digest(key));
    let Ok(mut candidate) = WebhookSubscription::new(sub_id.clone(), url, secret) else {
        return error(Some(id), -32602, "Invalid webhook subscription");
    };

    // A one-minute minimum prevents a client from forcing tight refresh loops.
    let ttl_ms = match params.ttl_ms {
        None => 86_400_000,
        Some(ms) if ms > 0 => ms.clamp(60_000, 86_400_000),
        Some(_) => return error(Some(id), -32602, "Invalid subscription lifetime"),
    };
    let mut subscriptions = server.subscriptions.lock().await;
    if subscriptions
        .active()
        .is_some_and(|(active, _)| active.id != sub_id)
    {
        return error(
            Some(id),
            -32602,
            "The dedicated queue already has an active subscription",
        );
    }
    let same_key = subscriptions
        .active()
        .is_some_and(|(active, _)| active.id == sub_id && active.encoded_secret() == secret);
    if !same_key && server.webhook.verify(&candidate).await.is_err() {
        return super::json_response(
            StatusCode::OK,
            &RpcFailure {
                jsonrpc: "2.0",
                id: Some(id),
                error: RpcError {
                    code: -32015,
                    message: "CallbackEndpointError",
                    data: Some(BTreeMap::from([("reason", "challenge_failed")])),
                },
            },
        );
    }
    let now = Utc::now();
    let expires = now + TimeDelta::milliseconds(ttl_ms);
    if let Some((active, _)) = subscriptions.active() {
        candidate = candidate.rotate_from(active, (now + TimeDelta::minutes(5)).timestamp());
    }
    if subscriptions.replace(Some((candidate, expires))).is_err() {
        return error(Some(id), -32603, "Could not save subscription");
    }

    success(
        id,
        SubscriptionResult {
            id: sub_id,
            refresh_before: expires.to_rfc3339(),
            cursor: None,
            truncated: false,
        },
    )
}

async fn unsubscribe(server: &DotJobServer, params: &str, id: RawJson<'_>) -> Response {
    let Ok(params) = facet_json::from_str_borrowed::<SubscriptionParams<'_>>(params) else {
        return error(Some(id), -32602, "Invalid event subscription");
    };
    let Some(url) = callback_url(&params) else {
        return error(Some(id), -32602, "Invalid event subscription");
    };
    let mut subscriptions = server.subscriptions.lock().await;
    if subscriptions
        .current
        .as_ref()
        .is_some_and(|(sub, _)| sub.url == url)
        && subscriptions.replace(None).is_err()
    {
        return error(Some(id), -32603, "Could not remove subscription");
    }
    success(id, Empty {})
}

fn success<'a>(id: RawJson<'a>, result: impl Facet<'a> + 'a) -> Response {
    super::json_response(
        StatusCode::OK,
        &RpcSuccess {
            jsonrpc: "2.0",
            id,
            result,
        },
    )
}

fn error(id: Option<RawJson<'_>>, code: i32, message: &'static str) -> Response {
    super::json_response(
        StatusCode::OK,
        &RpcFailure {
            jsonrpc: "2.0",
            id,
            error: RpcError {
                code,
                message,
                data: None,
            },
        },
    )
}
