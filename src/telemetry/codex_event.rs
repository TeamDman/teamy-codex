use super::CodexEventField;
use super::CodexEventFieldValue;
use facet::Facet;

/// Source identity and raw fields remain available even when no pair is found.
#[derive(Clone, Debug, Default, Facet, PartialEq)]
pub struct CodexEvent {
    pub source: Option<String>,
    pub session: Option<String>,
    pub call_id: Option<String>,
    pub name: String,
    pub fields: Vec<CodexEventField>,
}

impl CodexEvent {
    #[must_use]
    pub fn field(&self, key: &str) -> Option<&CodexEventFieldValue> {
        self.fields
            .iter()
            .find(|field| field.key == key)
            .map(|field| &field.value)
    }
}
