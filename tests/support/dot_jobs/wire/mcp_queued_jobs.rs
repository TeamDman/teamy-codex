use super::McpJobIdentity;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct McpQueuedJobs {
    pub(crate) jobs: Vec<McpJobIdentity>,
}
