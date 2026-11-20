use super::CALLBACK;
use super::CALLER;
use super::CONNECTOR;
use super::EVENT_NAME;
use super::mcp_endpoint::post_mcp;
use super::mcp_endpoint::rpc;
use super::wire::McpDeliveryDestination;
use super::wire::McpEmptyObject;
use super::wire::McpEventCatalog;
use super::wire::McpEventSubscription;
use super::wire::McpInitialization;
use super::wire::McpRpcResponse;
use super::wire::McpSubscriptionReceipt;
use chrono::DateTime;
use reqwest::Client;
use reqwest::StatusCode;

pub(crate) async fn subscribe(http: &Client, endpoint: &str) -> eyre::Result<String> {
    let initialize = post_mcp(http, endpoint, CONNECTOR)
        .body(concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","#,
            r#""capabilities":{},"clientInfo":{"name":"local-dot","version":"1"}}}"#
        ))
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let response: McpRpcResponse<McpInitialization> = facet_json::from_slice(&initialize)?;
    let McpEmptyObject {} = response.result.capabilities.events;
    let initialized_notification = post_mcp(http, endpoint, CONNECTOR)
        .body(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
        .send()
        .await?;
    assert_eq!(initialized_notification.status(), StatusCode::ACCEPTED);
    let catalog: McpEventCatalog = rpc(http, endpoint, "events/list", McpEmptyObject {}).await?;
    assert_eq!(catalog.events[0].name, EVENT_NAME);

    let subscribed: McpSubscriptionReceipt = rpc(
        http,
        endpoint,
        "events/subscribe",
        McpEventSubscription {
            name: EVENT_NAME,
            arguments: McpEmptyObject {},
            delivery: McpDeliveryDestination {
                mode: "webhook",
                url: CALLBACK,
                secret: Some("whsec_AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".to_owned()),
            },
        },
    )
    .await?;
    assert!(subscribed.id.starts_with("sub_"));
    let _refresh_before = DateTime::parse_from_rfc3339(&subscribed.refresh_before)?;
    Ok(subscribed.id)
}

pub(crate) async fn verify_unsubscribe(http: &Client, endpoint: &str) -> eyre::Result<()> {
    for _ in 0..2 {
        let McpEmptyObject {} = rpc(
            http,
            endpoint,
            "events/unsubscribe",
            McpEventSubscription {
                name: EVENT_NAME,
                arguments: McpEmptyObject {},
                delivery: McpDeliveryDestination {
                    mode: "webhook",
                    url: CALLBACK,
                    secret: None,
                },
            },
        )
        .await?;
    }
    let denied = http
        .post(format!("{endpoint}/jobs"))
        .bearer_auth(CALLER)
        .header("Content-Type", "application/json")
        .body(r#"{"prompt":"a job after unsubscribing"}"#)
        .send()
        .await?;
    assert_eq!(denied.status(), StatusCode::SERVICE_UNAVAILABLE);
    Ok(())
}
