use super::CodexEventField;
use facet::Facet;

/// Values a future OTLP adapter can transfer without stringifying primitives.
#[derive(Clone, Debug, Facet, PartialEq)]
#[repr(u8)]
pub enum CodexEventFieldValue {
    Empty,
    Text(String),
    Bool(bool),
    Integer(i64),
    Float(f64),
    Bytes(Vec<u8>),
    Array(Vec<CodexEventFieldValue>),
    Map(Vec<CodexEventField>),
}
