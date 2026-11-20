use super::CodexEventFieldValue;
use facet::Facet;

/// A typed field retained for inspection, including unrecognized keys.
#[derive(Clone, Debug, Facet, PartialEq)]
pub struct CodexEventField {
    pub key: String,
    pub value: CodexEventFieldValue,
}
