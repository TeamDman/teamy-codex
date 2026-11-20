//! JSON-RPC wire adapter for the connector.

#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "MCP uses dynamic JSON-RPC IDs, arguments and JSON Schema on the wire"
)]
use super::{DotJobServer, JOB_EVENT, JobId, WebhookSubscription};
use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::{TimeDelta, Utc};
use reqwest::Url;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

const PROTOCOL: &str = "2025-03-26";

pub(super) async fn handle(
    State(server): State<DotJobServer>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !server.connector_allowed(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(request) = serde_json::from_slice::<Value>(&body) else {
        return error(&Value::Null, -32700, "Invalid JSON");
    };
    let id = request.get("id").unwrap_or(&Value::Null);
    let Some(method) = request
        .get("method")
        .and_then(Value::as_str)
        .filter(|_| request["jsonrpc"] == "2.0")
    else {
        return error(&Value::Null, -32600, "Invalid request");
    };
    if request.get("id").is_none() {
        return StatusCode::ACCEPTED.into_response();
    }
    if !id.is_number() && !id.is_string() {
        return error(&Value::Null, -32600, "Invalid request ID");
    }

    let params = &request["params"];
    let result = match method {
        "initialize" => json!({
            "protocolVersion": PROTOCOL,
            "capabilities": {"tools": {}, "events": {}},
            "serverInfo": {"name": "teamy-dot-jobs", "version": env!("CARGO_PKG_VERSION")}
        }),
        "ping" => json!({}),
        "events/list" => event_catalog(),
        "events/subscribe" => return subscribe(&server, params, id).await,
        "events/unsubscribe" => return unsubscribe(&server, params, id).await,
        "tools/list" => tool_catalog(),
        "tools/call" => call_tool(&server, params),
        _ => return error(id, -32601, "Method not found"),
    };
    success(id, &result)
}

fn event_catalog() -> Value {
    json!({"events": [{
        "name": JOB_EVENT,
        "description": "A job was submitted to the dedicated Dot test queue.",
        "delivery": ["webhook"],
        "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
        "payloadSchema": {
            "type": "object",
            "properties": {"job_id": {"type": "string", "format": "uuid"}},
            "required": ["job_id"],
            "additionalProperties": false
        }
    }]})
}

fn tool_catalog() -> Value {
    json!({"tools": [
        {
            "name": "list_queued_jobs",
            "description": "List the IDs of queued jobs in the dedicated Dot test queue.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
            "annotations": {"readOnlyHint": true}
        },
        {
            "name": "claim_job",
            "description": "Claim one queued job and return its prompt and claim ID. A job can only be claimed once.",
            "inputSchema": {
                "type": "object",
                "properties": {"job_id": {"type": "string", "format": "uuid"}},
                "required": ["job_id"],
                "additionalProperties": false
            },
            "annotations": {"readOnlyHint": false, "destructiveHint": false}
        },
        {
            "name": "complete_job",
            "description": "Save the reply for the same job and claim ID. Each job can only be completed once.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "job_id": {"type": "string", "format": "uuid"},
                    "claim_id": {"type": "string", "format": "uuid"},
                    "reply": {"type": "string"}
                },
                "required": ["job_id", "claim_id", "reply"],
                "additionalProperties": false
            },
            "annotations": {"readOnlyHint": false, "destructiveHint": false}
        }
    ]})
}

fn call_tool(server: &DotJobServer, params: &Value) -> Value {
    let arguments = &params["arguments"];
    let tool = params["name"].as_str();
    let result = match tool {
        Some("list_queued_jobs") => {
            let mut jobs = server.queued_jobs();
            jobs.sort_unstable_by_key(ToString::to_string);
            Ok(
                json!({"jobs": jobs.into_iter().map(|id| json!({"job_id": id})).collect::<Vec<_>>() }),
            )
        }
        Some("claim_job") => claim(server, arguments),
        Some("complete_job") => complete(server, arguments),
        _ => Err("Unknown tool"),
    };
    match result {
        Ok(value) => json!({
            "content": [{"type": "text", "text": value.to_string()}],
            "structuredContent": value
        }),
        Err(message) => json!({"isError": true, "content": [{"type": "text", "text": message}]}),
    }
}

fn claim(server: &DotJobServer, params: &Value) -> Result<Value, &'static str> {
    let job_id: JobId = parse_id(params, "job_id")?;
    let (claim_id, prompt) = server.claim(job_id)?;
    Ok(json!({"job_id": job_id, "claim_id": claim_id.to_string(), "prompt": prompt}))
}

fn complete(server: &DotJobServer, params: &Value) -> Result<Value, &'static str> {
    let job_id: JobId = parse_id(params, "job_id")?;
    let claim_id: Uuid = parse_id(params, "claim_id")?;
    let reply = params["reply"].as_str().ok_or("Missing reply text")?;
    server.complete(job_id, claim_id, reply)?;
    Ok(json!({"job_id": job_id, "phase": "completed"}))
}

fn parse_id<T: std::str::FromStr>(params: &Value, name: &str) -> Result<T, &'static str> {
    params[name]
        .as_str()
        .and_then(|id| id.parse().ok())
        .ok_or("Invalid identifier")
}

fn callback_url(params: &Value) -> Option<Url> {
    let args = params.get("arguments");
    if params["name"] != JOB_EVENT
        || params["delivery"]["mode"] != "webhook"
        || !params["cursor"].is_null()
        || args.is_some_and(|args| !args.as_object().is_some_and(serde_json::Map::is_empty))
    {
        return None;
    }
    let url = Url::parse(params["delivery"]["url"].as_str()?).ok()?;
    WebhookSubscription::validate_url(&url).ok()?;
    Some(url)
}

async fn subscribe(server: &DotJobServer, params: &Value, id: &Value) -> Response {
    let Some(url) = callback_url(params) else {
        return error(id, -32602, "Invalid event subscription");
    };
    let Some(secret) = params["delivery"]["secret"].as_str() else {
        return error(id, -32602, "Missing webhook secret");
    };
    // The single configured connector principal owns this queue. The event has
    // no filters, so its subscription identity only varies with the callback.
    let key = format!("dot-test-connector\n{JOB_EVENT}\n{url}\n{{}}");
    let sub_id = format!("sub_{:x}", Sha256::digest(key));
    let Ok(mut candidate) = WebhookSubscription::new(sub_id.clone(), url, secret) else {
        return error(id, -32602, "Invalid webhook subscription");
    };

    // A one-minute minimum prevents a client from forcing tight refresh loops.
    let ttl_ms = match params.get("ttlMs") {
        None | Some(Value::Null) => 86_400_000,
        Some(ttl) => {
            let Some(ms) = ttl.as_i64().filter(|ms| *ms > 0) else {
                return error(id, -32602, "Invalid subscription lifetime");
            };
            ms.clamp(60_000, 86_400_000)
        }
    };
    let mut subscriptions = server.subscriptions.lock().await;
    if subscriptions
        .active()
        .is_some_and(|(active, _)| active.id != sub_id)
    {
        return error(
            id,
            -32602,
            "The dedicated queue already has an active subscription",
        );
    }
    // A currently active, verified subscription can refresh the URL/key pair.
    // The refreshed key still needs to pass callback verification.
    if !subscriptions
        .active()
        .is_some_and(|(active, _)| active.id == sub_id && active.encoded_secret() == secret)
        && server.webhook.verify(&candidate).await.is_err()
    {
        return Json(json!({"jsonrpc": "2.0", "id": id, "error": {
            "code": -32015, "message": "CallbackEndpointError", "data": {"reason": "challenge_failed"}
        }})).into_response();
    }
    let now = Utc::now();
    let expires = now + TimeDelta::milliseconds(ttl_ms);
    if let Some((active, _)) = subscriptions.active() {
        candidate = candidate.rotate_from(active, (now + TimeDelta::minutes(5)).timestamp());
    }
    if subscriptions.replace(Some((candidate, expires))).is_err() {
        return error(id, -32603, "Could not save subscription");
    }

    success(
        id,
        &json!({
            "id": sub_id,
            "refreshBefore": expires.to_rfc3339(),
            "cursor": null,
            "truncated": false
        }),
    )
}

async fn unsubscribe(server: &DotJobServer, params: &Value, id: &Value) -> Response {
    let Some(url) = callback_url(params) else {
        return error(id, -32602, "Invalid event subscription");
    };
    let mut subscriptions = server.subscriptions.lock().await;
    if subscriptions
        .current
        .as_ref()
        .is_some_and(|(sub, _)| sub.url == url)
        && subscriptions.replace(None).is_err()
    {
        return error(id, -32603, "Could not remove subscription");
    }
    success(id, &json!({}))
}

fn success(id: &Value, result: &Value) -> Response {
    Json(json!({"jsonrpc": "2.0", "id": id, "result": result})).into_response()
}

fn error(id: &Value, code: i32, message: &str) -> Response {
    Json(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}))
        .into_response()
}
