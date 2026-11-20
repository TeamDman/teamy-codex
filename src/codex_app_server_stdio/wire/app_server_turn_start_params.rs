use super::app_server_read_only_sandbox_policy::AppServerReadOnlySandboxPolicy;
use super::app_server_text_input::AppServerTextInput;
use facet::Facet;

#[derive(Facet)]
pub(crate) struct AppServerTurnStartParams<'a> {
    #[facet(rename = "threadId")]
    pub(crate) thread_id: &'a str,
    pub(crate) input: Vec<AppServerTextInput<'a>>,
    #[facet(rename = "approvalPolicy")]
    pub(crate) approval_policy: &'a str,
    #[facet(rename = "sandboxPolicy")]
    pub(crate) sandbox_policy: AppServerReadOnlySandboxPolicy<'a>,
}
