use super::CONNECTOR;
use super::wire::McpRpcRequest;
use super::wire::McpRpcResponse;
use super::wire::McpToolArguments;
use super::wire::McpToolResult;
use facet::Facet;
use reqwest::Client;
use reqwest::RequestBuilder;

pub(super) fn post_mcp(http: &Client, endpoint: &str, bearer: &str) -> RequestBuilder {
    http.post(format!("{endpoint}/mcp"))
        .bearer_auth(bearer)
        .header("Accept", "application/json, text/event-stream")
        .header("Content-Type", "application/json")
}

pub(super) async fn rpc<'facet, T: Facet<'facet>, R: Facet<'static>>(
    http: &Client,
    endpoint: &str,
    method: &'facet str,
    params: T,
) -> eyre::Result<R> {
    let body = facet_json::to_vec(&McpRpcRequest {
        jsonrpc: "2.0",
        id: 1,
        method,
        params,
    })?;
    let response = post_mcp(http, endpoint, CONNECTOR)
        .body(body)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let envelope: McpRpcResponse<R> = facet_json::from_slice(&response)?;
    Ok(envelope.result)
}

pub(super) async fn call_tool<'facet, T: Facet<'facet>, R: Facet<'static>>(
    http: &Client,
    endpoint: &str,
    name: &'facet str,
    arguments: T,
) -> eyre::Result<McpToolResult<R>> {
    rpc(
        http,
        endpoint,
        "tools/call",
        McpToolArguments { name, arguments },
    )
    .await
}
