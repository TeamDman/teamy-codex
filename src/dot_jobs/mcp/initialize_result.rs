use super::mcp_capabilities::McpCapabilities;
use facet::Facet;
use std::collections::BTreeMap;

#[derive(Facet)]
#[facet(rename_all = "camelCase")]
pub(super) struct InitializeResult {
    pub protocol_version: &'static str,
    pub capabilities: McpCapabilities,
    pub server_info: BTreeMap<&'static str, &'static str>,
}
