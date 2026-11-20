/// Known decision fields; the original event still holds all other fields.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CodexToolDecision {
    pub tool_name: Option<String>,
    pub decision: Option<String>,
    pub decision_source: Option<String>,
}
